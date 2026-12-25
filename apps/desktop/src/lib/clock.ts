export interface Clock {
  now(): number
  /** A stable subscription snapshot when the current time can change between notifications. */
  getSnapshot?(): number
  subscribe(listener: () => void): () => void
  /** Minute-cadence snapshot and subscription for coarse age labels (avoids 1 Hz idle wakeups). */
  getMinuteSnapshot?(): number
  subscribeMinute?(listener: () => void): () => void
}

const MINUTE_MS = 60_000
/** The longest delay `setTimeout` keeps; a longer one fires at once. */
export const MAX_TIMER_DELAY_MS = 2_147_483_647

/** Only presentation snapshots pause. Deadlines and user actions always read wall time. */
export function createSystemClock(page: Document | undefined = globalThis.document): Clock {
  let hidden = false

  function cadence(ms: number) {
    const listeners = new Set<() => void>()
    let snapshot = Date.now()
    let timer: ReturnType<typeof setInterval> | undefined

    function stop() {
      if (timer !== undefined) clearInterval(timer)
      timer = undefined
    }

    function start(now: number) {
      snapshot = now
      if (!listeners.size || hidden) return
      timer = setInterval(() => {
        snapshot = Date.now()
        for (const notify of listeners) notify()
      }, ms)
    }

    function subscribe(listener: () => void) {
      if (!seconds.listeners.size && !minutes.listeners.size) {
        hidden = page?.visibilityState === 'hidden'
        page?.addEventListener('visibilitychange', visibilityChanged)
      }
      const first = !listeners.size
      listeners.add(listener)
      if (first) start(Date.now())
      return () => {
        listeners.delete(listener)
        if (!listeners.size) stop()
        if (!seconds.listeners.size && !minutes.listeners.size)
          page?.removeEventListener('visibilitychange', visibilityChanged)
      }
    }
    return { listeners, start, stop, subscribe, read: () => snapshot }
  }

  const seconds = cadence(1000)
  const minutes = cadence(MINUTE_MS)
  function visibilityChanged() {
    const next = page?.visibilityState === 'hidden'
    if (hidden === next) return
    hidden = next
    if (hidden) {
      seconds.stop()
      minutes.stop()
      return
    }
    // A single render can read both clocks, including on the other side of midnight.
    const now = Date.now()
    seconds.start(now)
    minutes.start(now)
    for (const notify of new Set([...seconds.listeners, ...minutes.listeners])) notify()
  }

  return {
    now: () => Date.now(),
    getSnapshot: seconds.read,
    subscribe: seconds.subscribe,
    getMinuteSnapshot: minutes.read,
    subscribeMinute: minutes.subscribe
  }
}
