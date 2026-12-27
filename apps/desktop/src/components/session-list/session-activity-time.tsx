import { useContext, useSyncExternalStore } from 'react'
import { PresentationClock } from '@/lib/presentation-clock'
import { activityTimeLabel } from './session-list-wording'
import type { SessionState } from './session-list-view'

/**
 * When a row or card's Session was last active. The app gives the time, and when this run saw the
 * Session read (`readAtMs`, its unread mark cleared); a fixture gives a label and no clock, and its
 * state shows as given.
 */
export type SessionActivity = ({ timeLabel: string } | { lastActivityAtMs: number; readAtMs?: number }) & {
  /** Restore the grey ring when no Turn or attention mark is visible. This never changes the Activity group. */
  hasBackgroundTask?: boolean
}

const unsubscribed = () => () => {}

/** A value of the second clock; `active: false` reads it once without waking on later ticks. */
function useTickValue<T>(read: (now: number) => T, active: boolean): T {
  const clock = useContext(PresentationClock)
  const now = clock.getSnapshot ?? clock.now
  return useSyncExternalStore(active ? clock.subscribe : unsubscribed, () => read(now()))
}

/**
 * The states that are news once: a Turn that finished or failed. The others last while they are
 * true (a Turn at work, background tasks, a Request waiting on the user, a held queue, an error),
 * read or not.
 */
const newsStates = new Set<SessionState>(['done', 'failed'])

/** How long a read Session keeps its news mark after it was read or, read already, finished (owner, 2026-12-03). */
export const readMarkMs = 30_000

export function markExpiresAt(lastActivityAtMs: number, readAtMs?: number) {
  return Math.max(lastActivityAtMs, readAtMs ?? 0) + readMarkMs
}

/**
 * The state a row or card shows, as its icon alone. Done and Failed show while the Session is
 * unread and give way to the background ring or idle 30 seconds after it was read (or finished, if it finished while read),
 * so a mark is news, after T3 Code's unseen completion and failure. A Session still waiting on
 * the user keeps its mark however often it is opened.
 */
export function useShownState(session: { state: SessionState; unread: boolean } & SessionActivity): SessionState {
  const until =
    newsStates.has(session.state) && !session.unread && 'lastActivityAtMs' in session
      ? markExpiresAt(session.lastActivityAtMs, session.readAtMs)
      : undefined
  const clock = useContext(PresentationClock)
  // Only a read mark that has not faded yet waits on the clock for the second that fades it.
  const fading = until !== undefined && clock.now() < until
  const fresh = useTickValue((now) => now < (until ?? now), fading)
  const shown = until === undefined || (fading && fresh) ? session.state : 'idle'
  return shown === 'idle' && session.hasBackgroundTask ? 'background' : shown
}

/** Only a visible age subscribes. Read marks use the independent, faster clock above. */
export function ActivityTime({ timestamp }: { timestamp: number }) {
  const clock = useContext(PresentationClock)
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(clock.subscribeMinute ?? clock.subscribe, () => activityTimeLabel(timestamp, now()))
}

const liveStates = new Set<SessionState>(['working', 'background', 'needs-approval', 'needs-answer'])

export function SessionAge({ session }: { session: { state: SessionState } & SessionActivity }) {
  if (liveStates.has(session.state)) return null
  return (
    <span data-slot="activity-age" className="whitespace-nowrap tabular-nums">
      {'timeLabel' in session ? session.timeLabel : <ActivityTime timestamp={session.lastActivityAtMs} />}
    </span>
  )
}
