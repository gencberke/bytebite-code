import { useContext, useSyncExternalStore } from 'react'
import { PresentationClock } from '@/lib/presentation-clock'
import type { SessionState } from './session-list-view'
import { activityTimeLabel } from './session-list-wording'

/** What a row or card is given about when it was last active: a formatted label, or the time itself. */
export type SessionActivity = { timeLabel: string } | { lastActivityAtMs: number }

/** Only the displayed age subscribes to minute ticks, and only a changed label renders again. */
function SessionActivityTime({ timestamp }: { timestamp: number }) {
  return useMinuteValue((now) => activityTimeLabel(timestamp, now))
}

/** The age a row or card shows: its label as given, or one that follows the minute clock. */
export function SessionAge({ session }: { session: SessionActivity }) {
  return 'timeLabel' in session ? session.timeLabel : <SessionActivityTime timestamp={session.lastActivityAtMs} />
}

const unsubscribed = () => () => {}

/** A value of the minute clock; `active: false` reads it once without waking on later minutes. */
export function useMinuteValue<T>(read: (now: number) => T, active = true): T {
  const clock = useContext(PresentationClock)
  const subscribe = active ? (clock.subscribeMinute ?? clock.subscribe) : unsubscribed
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(subscribe, () => read(now()))
}

/** While these last, the state itself is the news; an age beside it adds nothing (row and card). */
const statesWithoutAge = new Set<SessionState>(['working', 'background', 'needs-approval', 'needs-answer'])

export function showsAge(state: SessionState) {
  return !statesWithoutAge.has(state)
}

/** How long a read Session keeps its Done tick after it finished. Unread keeps it until read. */
const readDoneTickMs = 5 * 60_000

/**
 * The state a row or card shows. A Done the user has read fades back to idle a few minutes after the
 * Session finished, so ticks mark only news (after T3 Code's unseen completion).
 */
export function useShownState(session: { state: SessionState; unread: boolean } & SessionActivity): SessionState {
  const finishedAt =
    session.state === 'done' && !session.unread && 'lastActivityAtMs' in session ? session.lastActivityAtMs : undefined
  const clock = useContext(PresentationClock)
  // Only a read Done whose tick has not faded yet waits for the minute that fades it.
  const fading = finishedAt !== undefined && clock.now() - finishedAt < readDoneTickMs
  const fresh = useMinuteValue((now) => now - (finishedAt ?? now) < readDoneTickMs, fading)
  return finishedAt === undefined || (fading && fresh) ? session.state : 'idle'
}
