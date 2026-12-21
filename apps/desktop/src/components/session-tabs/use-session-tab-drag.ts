import { useLayoutEffect, useRef } from 'react'

export type PlaceTab = (id: string, before: string | undefined, fromSidebar: boolean) => void

/** Keep the gesture inside the window. Native file drops belong to the desktop host. */
export function useSessionTabDrag(place?: PlaceTab) {
  const strip = useRef<HTMLElement>(null)
  const latest = useRef(place)
  useLayoutEffect(() => {
    latest.current = place
  })
  useLayoutEffect(() => {
    const nav = strip.current
    const shell = nav?.closest<HTMLElement>('[data-slot="app-shell"]')
    if (!nav || !shell) return
    let cancel: (() => void) | undefined
    const start = (event: PointerEvent) => {
      if (!latest.current || event.button !== 0 || event.ctrlKey || !event.isPrimary || event.pointerType === 'touch')
        return
      if (!(event.target instanceof Element)) return
      const tab = event.target.closest<HTMLElement>('[data-tab-handle]')
      const row = event.target.closest<HTMLElement>('[data-session-row-id]')
      const source = tab ?? row
      const id = tab?.dataset.tabHandle ?? row?.dataset.sessionRowId
      if (
        !source ||
        !id ||
        (tab ? !nav.contains(tab) : event.target.closest('button,input,textarea,a,[contenteditable]'))
      )
        return
      cancel?.()
      const controller = new AbortController()
      const options = { signal: controller.signal, capture: true }
      let active = false
      let cancelled = false
      let marker: HTMLElement | undefined
      const clear = () => {
        marker?.removeAttribute('data-insert')
        marker = undefined
      }
      const target = (e: PointerEvent) => {
        clear()
        // The empty bar after the tabs takes a drop too: it places the tab last.
        const zone = (nav.parentElement ?? nav).getBoundingClientRect()
        if (e.clientX < zone.left || e.clientX > zone.right || e.clientY < zone.top || e.clientY > zone.bottom) return
        const box = nav.getBoundingClientRect()
        if (e.clientX < box.left + 20) nav.scrollLeft -= 16
        if (e.clientX > box.right - 20) nav.scrollLeft += 16
        const tabs = [...nav.querySelectorAll<HTMLElement>('[data-tab-id]')].filter((t) => t.dataset.tabId !== id)
        const before = tabs.find((t) => {
          const rect = t.getBoundingClientRect()
          return e.clientX < rect.left + rect.width / 2
        })
        marker = before ?? tabs.at(-1)
        marker?.setAttribute('data-insert', before ? 'before' : 'after')
        return { before: before?.dataset.tabId }
      }
      const finish = () => {
        controller.abort()
        cancel = undefined
        clear()
        if (!active) return
        shell.removeAttribute('data-dragging-tab')
        source.removeAttribute('data-tab-dragging')
        // WebKit may synthesize a click on the captured row after pointerup.
        const block = (e: MouseEvent) => {
          if (e.detail && e.target instanceof Node && source.contains(e.target)) {
            e.preventDefault()
            e.stopPropagation()
          }
        }
        window.addEventListener('click', block, true)
        setTimeout(() => window.removeEventListener('click', block, true), 0)
      }
      cancel = finish
      window.addEventListener(
        'pointermove',
        (e) => {
          if (e.pointerId !== event.pointerId || cancelled) return
          if (!e.buttons) return finish()
          if (!active) {
            if (Math.hypot(e.clientX - event.clientX, e.clientY - event.clientY) < 5) return
            if (!source.isConnected) return finish()
            shell.setAttribute('data-dragging-tab', '')
            source.setAttribute('data-tab-dragging', '')
            active = true
          }
          target(e)
        },
        options
      )
      window.addEventListener(
        'pointerup',
        (e) => {
          if (e.pointerId !== event.pointerId) return
          const drop = active && !cancelled && source.isConnected && target(e)
          finish()
          if (drop) latest.current?.(id, drop.before, !tab)
        },
        options
      )
      window.addEventListener(
        'pointercancel',
        (e) => {
          if (e.pointerId === event.pointerId) finish()
        },
        options
      )
      window.addEventListener(
        'keydown',
        (e) => {
          if (e.key !== 'Escape' || !active) return
          e.preventDefault()
          e.stopPropagation()
          // Keep listening until release so a click generated after Escape cannot select the source.
          cancelled = true
          clear()
          source.removeAttribute('data-tab-dragging')
          shell.removeAttribute('data-dragging-tab')
        },
        options
      )
      window.addEventListener('blur', finish, { signal: controller.signal })
    }
    shell.addEventListener('pointerdown', start)
    return () => {
      cancel?.()
      shell.removeEventListener('pointerdown', start)
    }
  }, [])
  return strip
}
