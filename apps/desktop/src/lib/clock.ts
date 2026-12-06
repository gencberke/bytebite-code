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

/** Cache the observed tick so useSyncExternalStore always has a stable snapshot. */
export function createSystemClock(): Clock {
  let now = Date.now()
  let timer: ReturnType<typeof setInterval> | undefined
  const listeners = new Set<() => void>()
  let minuteNow = Date.now()
  let minuteTimer: ReturnType<typeof setInterval> | undefined
  const minuteListeners = new Set<() => void>()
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
    },
    getMinuteSnapshot: () => minuteNow,
    subscribeMinute(listener) {
      minuteListeners.add(listener)
      if (!minuteTimer) {
        minuteNow = Date.now()
        minuteTimer = setInterval(() => {
          minuteNow = Date.now()
          for (const notify of minuteListeners) notify()
        }, MINUTE_MS)
      }
      return () => {
        minuteListeners.delete(listener)
        if (!minuteListeners.size && minuteTimer) {
          clearInterval(minuteTimer)
          minuteTimer = undefined
        }
      }
    }
  }
}
