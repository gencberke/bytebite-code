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

// A viewport notification can reveal a whole page at once. Yield between renderers
// even when all dynamic imports are warm and would otherwise run in one microtask chain.
type PreviewJob = { signal: AbortSignal; run: () => Promise<void> }
const previews = new Set<PreviewJob>()

export function enqueuePreview(signal: AbortSignal, run: () => Promise<void>) {
  if (signal.aborted) return
  const job = { signal, run }
  previews.add(job)
  if (previews.size === 1) setTimeout(runNextPreview, 0)
}

async function runNextPreview() {
  for (const job of previews) {
    if (job.signal.aborted) {
      previews.delete(job)
      continue
    }
    try {
      await job.run()
    } finally {
      previews.delete(job)
      if (previews.size) setTimeout(runNextPreview, 0)
    }
    return
  }
}
