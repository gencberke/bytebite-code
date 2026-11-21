import { useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { flushSync } from 'react-dom'

/**
 * Whether a row of chips must drop to their icons: true while their labels would overflow it.
 * The row lays its chips out on one line without shrinking them, so overflowing shows as a
 * scroll width beyond its own. The width the labels needed is kept, so the labels return once
 * the row is that wide again. `layoutKey` names which tracks the row holds.
 */
export function useCompactRow(row: RefObject<HTMLElement | null>, layoutKey: string) {
  const [compact, setCompact] = useState(false)
  const neededWidth = useRef(0)

  useLayoutEffect(() => {
    const element = row.current
    if (!element || typeof ResizeObserver === 'undefined') return
    const check = () => {
      if (element.dataset.compact === undefined) {
        if (element.scrollWidth > element.clientWidth + 1) {
          neededWidth.current = element.scrollWidth
          setCompact(true)
        }
      } else if (element.clientWidth >= neededWidth.current) {
        setCompact(false)
      }
    }
    // The tracks change size when a label changes; the row when the window or a panel does.
    // The switch lands before the next paint, so the labels never show overflowing for a frame.
    const observer = new ResizeObserver(() => flushSync(check))
    observer.observe(element)
    for (const track of element.children) observer.observe(track)
    check()
    return () => observer.disconnect()
  }, [row, layoutKey])

  return compact
}
