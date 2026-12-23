import { useLayoutEffect, useState, type RefObject } from 'react'

export function panelLimit({ min, max }: { min: number; max: number }, available: number) {
  return Math.max(min, Math.min(max, available))
}

/** The element's own width as it changes. Undefined until it has been laid out. */
export function useElementWidth(ref: RefObject<HTMLElement | null>) {
  const [width, setWidth] = useState<number>()
  useLayoutEffect(() => {
    const element = ref.current
    if (!element) return
    const measure = () => setWidth(element.clientWidth || undefined)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    return () => observer.disconnect()
  }, [ref])
  return width
}
