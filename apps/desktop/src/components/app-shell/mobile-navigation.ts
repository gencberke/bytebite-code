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

export type MobilePage = 'list' | 'session' | 'sidebar'

export function useMobileNavigation() {
  const web = typeof document !== 'undefined' && !!document.querySelector('#root[data-remote-web]')
  const mobile = useSyncExternalStore(web ? watchWidth : ignore, web ? narrow : wide, wide)
  const [page, setPage] = useState<MobilePage>('list')
  const openSession = useCallback(() => setPage('session'), [])
  return {
    web,
    page: mobile ? page : undefined,
    openSession: mobile ? openSession : undefined,
    showSidebar: () => setPage('sidebar'),
    showList: () => setPage('list')
  }
}

// Reflect only the number of visible layers in browser history. Never put
// Session ids, queries or the contents of a draft in a URL or history entry.
export function useMobileBack(page: MobilePage | undefined, layers: (() => void)[]) {
  const current = useRef(layers)
  useLayoutEffect(() => {
    current.current = layers
  })
  // history.go() finishes asynchronously. A new session may already be open
  // when the browser acknowledges closing the previous drawer or workspace.
  const returningTo = useRef<number | undefined>(undefined)
  const syncHistory = useCallback(() => {
    if (returningTo.current !== undefined) return
    const depth = current.current.length
    const previous = window.history.state?.mobileDepth ?? 0
    if (previous > depth) {
      returningTo.current = depth
      window.history.go(depth - previous)
      return
    }
    for (let i = previous + 1; i <= depth; i++) {
      window.history.pushState({ ...window.history.state, mobileDepth: i }, '')
    }
  }, [])
  const enabled = !!page
  useLayoutEffect(() => {
    if (!enabled) return
    const back = () => {
      const depth = window.history.state?.mobileDepth ?? 0
      const requested = returningTo.current
      returningTo.current = undefined
      if (depth === requested) {
        syncHistory()
        return
      }
      const stack = current.current
      for (let i = stack.length - 1; i >= depth; i--) stack[i]?.()
    }
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing || event.defaultPrevented) return
      if (document.querySelector('[role="dialog"],[role="menu"],[role="listbox"],[data-slot="popover-content"]')) return
      if (current.current.length < 2) return
      event.preventDefault()
      current.current.at(-1)?.()
    }
    window.addEventListener('popstate', back)
    window.addEventListener('keydown', escape)
    return () => {
      returningTo.current = undefined
      window.removeEventListener('popstate', back)
      window.removeEventListener('keydown', escape)
    }
  }, [enabled, syncHistory])

  const depth = layers.length
  useLayoutEffect(() => {
    if (enabled) syncHistory()
  }, [enabled, depth, syncHistory])
}
