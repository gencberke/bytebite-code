import { useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { flushSync } from 'react-dom'

/**
 * Whether a row of chips must drop to their icons: true while their labels would overflow it.
 * The row lays its chips out on one line without shrinking them, so overflowing shows as a
 * scroll width beyond its own. Each check measures the row with its labels, whatever it shows
 * now, so a compact row returns to its labels as soon as they fit: after the row widens, and
 * also after a label shortens, such as another Session's model or branch (GEN-198). The test
 * runs inside one layout pass, so the labels never show overflowing for a frame. `layoutKey`
 * names which tracks the row holds.
 */
export function useCompactRow(row: RefObject<HTMLElement | null>, layoutKey: string) {
  const [compact, setCompact] = useState(false)
  const compactRef = useRef(compact)
  compactRef.current = compact

  useLayoutEffect(() => {
    const element = row.current
    if (!element || typeof ResizeObserver === 'undefined') return
    const check = (sync: boolean) => {
      // Measure without the compact layout, then put React's attribute back exactly as it was.
      const shown = element.getAttribute('data-compact')
      if (shown !== null) element.removeAttribute('data-compact')
      const overflows = element.scrollWidth > element.clientWidth + 1
      if (shown !== null) element.setAttribute('data-compact', shown)
      if (overflows === compactRef.current) return
      compactRef.current = overflows
      if (sync) flushSync(() => setCompact(overflows))
      else setCompact(overflows)
    }
    // The tracks change size when a label changes; the row when the window or a panel does. A
    // hidden label changes no size, so text changes are watched as well.
    const observer = new ResizeObserver(() => check(true))
    observer.observe(element)
    for (const track of element.children) observer.observe(track)
    const texts = new MutationObserver(() => check(true))
    texts.observe(element, { subtree: true, childList: true, characterData: true })
    check(false)
    return () => {
      observer.disconnect()
      texts.disconnect()
    }
  }, [row, layoutKey])

  return compact
}
