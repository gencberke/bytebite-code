import { createContext, useContext, useSyncExternalStore } from 'react'
import { createSystemClock, type Clock } from './clock'

/** Fixtures default to the real clock; the app and clock-driven fixtures provide their own. */
export const PresentationClock = createContext<Clock>(createSystemClock())

export function usePresentationTime(precision: 'tick' | 'current' = 'tick') {
  const clock = useContext(PresentationClock)
  const tick = useSyncExternalStore(clock.subscribe, clock.getSnapshot ?? clock.now)
  return precision === 'current' ? clock.now() : tick
}
