export interface Clock {
  now(): number
  /** A stable subscription snapshot when the current time can change between notifications. */
  getSnapshot?(): number
  subscribe(listener: () => void): () => void
}

/** Cache the observed tick so useSyncExternalStore always has a stable snapshot. */
export function createSystemClock(): Clock {
  let now = Date.now()
  let timer: ReturnType<typeof setInterval> | undefined
  const listeners = new Set<() => void>()
  return {
    now: () => Date.now(),
    getSnapshot: () => now,
    subscribe(listener) {
      listeners.add(listener)
      if (!timer) {
        now = Date.now()
        timer = setInterval(() => {
          now = Date.now()
          for (const notify of listeners) notify()
        }, 1000)
      }
      return () => {
        listeners.delete(listener)
        if (!listeners.size && timer) {
          clearInterval(timer)
          timer = undefined
        }
      }
    }
  }
}
