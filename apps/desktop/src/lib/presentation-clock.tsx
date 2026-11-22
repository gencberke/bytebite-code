import { createContext, useContext, useSyncExternalStore } from 'react'
import { createSystemClock, type Clock } from './clock'

/** Fixtures default to the real clock; the app and clock-driven fixtures provide their own. */
export const PresentationClock = createContext<Clock>(createSystemClock())

const inactiveClock: Clock = { now: () => 0, subscribe: () => () => {} }

export function usePresentationTime(precision: 'tick' | 'current' = 'tick', enabled = true) {
  const presentation = useContext(PresentationClock)
  const clock = enabled ? presentation : inactiveClock
  const tick = useSyncExternalStore(clock.subscribe, clock.getSnapshot ?? clock.now)
  return precision === 'current' ? clock.now() : tick
}
