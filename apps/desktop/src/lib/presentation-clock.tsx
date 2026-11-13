import { createContext, useContext, useSyncExternalStore } from 'react'
import { createSystemClock, type Clock } from './clock'

/** Fixtures default to the real clock; the mock composition root injects its clock. */
export const PresentationClock = createContext<Clock>(createSystemClock())

export function usePresentationTime() {
  const clock = useContext(PresentationClock)
  return useSyncExternalStore(clock.subscribe, clock.now)
}
