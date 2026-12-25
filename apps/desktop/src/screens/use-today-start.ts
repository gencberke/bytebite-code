import { useContext, useSyncExternalStore } from 'react'
import { PresentationClock } from '@/lib/presentation-clock'
import { localDayStart } from './activity-sections'

/** The local midnight that starts today, read on the minute clock so date groups turn over at midnight. */
export function useTodayStart() {
  const clock = useContext(PresentationClock)
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(clock.subscribeMinute ?? clock.subscribe, () => localDayStart(now()))
}
