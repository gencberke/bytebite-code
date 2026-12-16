import { useLayoutEffect, useRef, type RefObject } from 'react'

/** Give fast local reads one short window to paint together. Never wait for a live update. */
export const openingDelay = 100

export function useHistoryOpening(content: RefObject<HTMLElement | null>, populated: boolean, settle: () => void) {
  const shown = useRef(false)
  useLayoutEffect(() => {
    const root = content.current
    if (!root || !populated || shown.current) return
    const waiting = () =>
      !!root.querySelector('[data-turn-id] [data-history-pending]') &&
      !root.querySelector('[data-history-error], [data-turn-status="working"], [data-turn-status="stopping"]')
    if (!waiting()) {
      shown.current = true
      return
    }
    // Keep the actual layout mounted so text leases, ResizeObserver and end following work as usual.
    root.style.visibility = 'hidden'
    const observer = new window.MutationObserver(() => {
      if (!waiting()) reveal()
    })
    const cleanup = () => {
      observer.disconnect()
      clearTimeout(timer)
      root.style.removeProperty('visibility')
      root.parentElement?.removeEventListener('wheel', reveal)
      root.parentElement?.removeEventListener('pointerdown', reveal)
    }
    const reveal = () => {
      shown.current = true
      cleanup()
      settle()
    }
    const timer = setTimeout(reveal, openingDelay)
    observer.observe(root, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['data-history-error', 'data-turn-status', 'data-history-pending']
    })
    root.parentElement?.addEventListener('wheel', reveal, { passive: true })
    root.parentElement?.addEventListener('pointerdown', reveal)
    return cleanup
  }, [content, populated, settle])
}
