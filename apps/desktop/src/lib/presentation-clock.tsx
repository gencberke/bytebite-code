import { createContext, useContext, useEffect, useReducer, useSyncExternalStore } from 'react'
import { createSystemClock, MAX_TIMER_DELAY_MS, type Clock } from './clock'

/** Fixtures default to the real clock; the app and clock-driven fixtures provide their own. */
export const PresentationClock = createContext<Clock>(createSystemClock())

const inactiveClock: Clock = { now: () => 0, subscribe: () => () => {} }

export function usePresentationTime(precision: 'tick' | 'current' = 'tick', enabled = true) {
  const presentation = useContext(PresentationClock)
  const clock = enabled ? presentation : inactiveClock
  const tick = useSyncExternalStore(clock.subscribe, clock.getSnapshot ?? clock.now)
  return precision === 'current' ? clock.now() : tick
}

/**
 * The presentation time for a view that changes only at instants it can name: `nextChangeAtMs`
 * says when the view next changes from a given time, and the component renders again then, not
 * on every tick. Undefined means it never changes by itself.
 */
export function usePresentationTimeUntilChange(nextChangeAtMs: (nowMs: number) => number | undefined) {
  const clock = useContext(PresentationClock)
  const [wakes, wake] = useReducer((count: number) => count + 1, 0)
  const nowMs = clock.now()
  const changesAtMs = nextChangeAtMs(nowMs)
  useEffect(() => {
    if (changesAtMs === undefined) return
    // A wake a moment early finds the same change still ahead and waits again.
    const timer = setTimeout(wake, Math.min(Math.max(changesAtMs - clock.now(), 0), MAX_TIMER_DELAY_MS))
    return () => clearTimeout(timer)
  }, [changesAtMs, clock, wakes])
  return nowMs
}
