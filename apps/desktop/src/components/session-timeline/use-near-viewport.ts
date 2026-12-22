import { useEffect, useRef, useState, type RefObject } from 'react'

// Share one observer across the history page. Once visible, keep local interaction state
// until normal history eviction. Unseen code never requests a renderer or a grammar.
const pending = new Map<Element, () => void>()
let observer: IntersectionObserver | undefined

export function useNearViewport<T extends HTMLElement>(enabled: boolean): [RefObject<T | null>, boolean] {
  const ref = useRef<T>(null)
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    const element = ref.current
    if (!enabled || seen || !element) return
    if (typeof IntersectionObserver === 'undefined') {
      setSeen(true)
      return
    }
    observer ??= new IntersectionObserver(
      (entries) => {
        for (const entry of entries) if (entry.isIntersecting) pending.get(entry.target)?.()
      },
      { rootMargin: '240px' }
    )
    pending.set(element, () => setSeen(true))
    observer.observe(element)
    return () => {
      pending.delete(element)
      observer?.unobserve(element)
      if (!pending.size) {
        observer?.disconnect()
        observer = undefined
      }
    }
  }, [enabled, seen])
  return [ref, enabled && seen]
}
