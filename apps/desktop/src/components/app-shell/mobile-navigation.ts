import { useCallback, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'

const query = '(max-width: 700px)'
const narrow = () => window.matchMedia(query).matches
function watchWidth(listener: () => void) {
  const media = window.matchMedia(query)
  media.addEventListener('change', listener)
  return () => media.removeEventListener('change', listener)
}
const ignore = () => () => undefined
const wide = () => false

export type MobileView = 'list' | 'session'

const onWeb = () => typeof document !== 'undefined' && !!document.querySelector('#root[data-remote-web]')

/** The web client on a phone's width. The desktop window never is. */
export function useNarrowWeb() {
  const web = onWeb()
  return useSyncExternalStore(web ? watchWidth : ignore, web ? narrow : wide, wide)
}

export function useMobileNavigation(arriving = false) {
  const web = onWeb()
  const mobile = useNarrowWeb()
  const [page, setPage] = useState<MobileView>(arriving ? 'session' : 'list')
  const openSession = useCallback(() => setPage('session'), [])
  return {
    web,
    page: mobile ? page : undefined,
    openSession: mobile ? openSession : undefined,
    showList: () => setPage('list')
  }
}

type Layers = { level: number; close: (() => void)[] }
const holders = new Set<Layers>()
/** What is open, from the page outwards. Each entry closes itself. */
const openLayers = () => [...holders].sort((a, b) => a.level - b.level).flatMap((holder) => holder.close)

// The browser has one history, so one writer keeps it. Reflect only the number of visible layers.
// Never put Session ids, queries or the contents of a draft in a URL or history entry.
//
// history.go() finishes asynchronously. A new session may already be open when the browser
// acknowledges closing the previous panel or workspace.
let returningTo: number | undefined
let scheduled = false
function syncHistory() {
  if (returningTo !== undefined || !holders.size) return
  const depth = openLayers().length
  const previous = window.history.state?.mobileDepth ?? 0
  if (previous > depth) {
    returningTo = depth
    window.history.go(depth - previous)
    return
  }
  for (let i = previous + 1; i <= depth; i++) window.history.pushState({ ...window.history.state, mobileDepth: i }, '')
}
/** Several holders change in one commit, such as one page replacing another. Write the result once. */
function scheduleHistory() {
  if (scheduled) return
  scheduled = true
  queueMicrotask(() => {
    scheduled = false
    syncHistory()
  })
}
function goBack() {
  const depth = window.history.state?.mobileDepth ?? 0
  const requested = returningTo
  returningTo = undefined
  if (depth === requested) return syncHistory()
  const stack = openLayers()
  for (let i = stack.length - 1; i >= depth; i--) stack[i]?.()
}
function escape(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.isComposing || event.defaultPrevented) return
  if (document.querySelector('[role="dialog"],[role="menu"],[role="listbox"],[data-slot="popover-content"]')) return
  const stack = openLayers()
  if (stack.length < 2) return
  event.preventDefault()
  stack.at(-1)?.()
}

/** Lets the browser's Back close what is open over a phone's list. `level` 0 is the Session screen,
 * 1 the places over it. */
export function useMobileBack(enabled: boolean, layers: (() => void)[], level = 0) {
  const holder = useRef<Layers>({ level, close: layers })
  useLayoutEffect(() => {
    holder.current.close = layers
  })
  useLayoutEffect(() => {
    if (!enabled) return
    const own = holder.current
    if (!holders.size) {
      returningTo = undefined
      window.addEventListener('popstate', goBack)
      window.addEventListener('keydown', escape)
    }
    holders.add(own)
    return () => {
      holders.delete(own)
      if (holders.size) return scheduleHistory()
      window.removeEventListener('popstate', goBack)
      window.removeEventListener('keydown', escape)
    }
  }, [enabled])
  const depth = layers.length
  useLayoutEffect(() => {
    if (enabled) scheduleHistory()
  }, [enabled, depth])
}
