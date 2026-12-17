import { createContext, useContext, useEffect, useState, type RefObject } from 'react'

/** The scroll container whose visible area decides which items stay mounted. */
export const ScrollViewContext = createContext<HTMLElement | null>(null)

/** How far outside the visible area an item is mounted ahead of scrolling, in pixels. */
const mountMargin = 800

/**
 * Whether `target` is within the mount margin of the surrounding scroll view, so a long list
 * mounts only the items a reader can reach soon. Without IntersectionObserver every target is near.
 */
export function useNearScrollView(target: RefObject<Element | null>, enabled: boolean) {
  const root = useContext(ScrollViewContext)
  const [near, setNear] = useState(false)
  useEffect(() => {
    const element = target.current
    if (!enabled || !element) return
    if (typeof IntersectionObserver === 'undefined') {
      setNear(true)
      return
    }
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries.at(-1)
        if (entry) setNear(entry.isIntersecting)
      },
      { root, rootMargin: `${mountMargin}px 0px` }
    )
    observer.observe(element)
    return () => {
      observer.disconnect()
      setNear(false)
    }
  }, [target, root, enabled])
  return enabled && near
}
