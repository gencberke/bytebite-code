import type { BackgroundActivity } from '@/app-source/background-tasks-source'
import type { ActivityGrouping } from '@/lib/activity-grouping'
import { markExpiresAt } from '@/components/session-list/session-activity-time'
import type { SessionState } from '@/components/session-list/session-list-view'
import { activityDateLabel, activityLabels } from '@/components/session-list/session-list-wording'
import type { SessionSummary } from '@/generated/contracts'
import { sessionState } from './session-list-mapping'

/** One section of the Activity view: its heading, an optional count, and its Sessions in order. */
export type ActivitySection = {
  id: string
  label: string
  count?: number
  nextExpiry?: number
  sessions: SessionSummary[]
}

/**
 * How urgently a state needs the user, lowest first (activity-view.md, open question: proposed and
 * built as the default). Errors come before approval Requests, and those before unanswered questions;
 * a held queue, whose messages wait for the user's Resume, comes last (GEN-245).
 */
const needsYouRank: Partial<Record<SessionState, number>> = {
  error: 0,
  failed: 0,
  limited: 0,
  'needs-approval': 1,
  'needs-answer': 2,
  paused: 3
}
/** Running work, including agents that outlive their Turn. */
const workingStates = new Set<SessionState>(['working', 'background'])

/** The local midnight that starts the day of `ms`. */
export function localDayStart(ms: number): number {
  const day = new Date(ms)
  day.setHours(0, 0, 0, 0)
  return day.getTime()
}

/** Newest activity first; equal times keep a stable order by Session ID. */
const byActivity = (a: SessionSummary, b: SessionSummary) =>
  b.lastActivityAtMs - a.lastActivityAtMs || a.id.localeCompare(b.id)

/**
 * Newest Turn first. A running Turn's events move its last activity many times a minute, so Working
 * is ordered by when the Turn started: a card moves when a Turn starts or ends, not while it runs.
 */
const turnStart = (session: SessionSummary) => session.latestTurnStartedAtMs ?? session.lastActivityAtMs
const byTurnStart = (a: SessionSummary, b: SessionSummary) => turnStart(b) - turnStart(a) || a.id.localeCompare(b.id)

/**
 * The Activity view's sections. Every listed Session appears exactly once, pinned and projectless
 * included, and a section without Sessions is left out. Reordering never marks anything read: this
 * only sorts the summaries it is given.
 */
export function activitySections(
  sessions: SessionSummary[],
  grouping: ActivityGrouping,
  background: (session: SessionSummary) => BackgroundActivity | undefined,
  todayStartMs: number,
  now = Date.now(),
  readAt?: (session: SessionSummary) => number | undefined,
  include?: (session: SessionSummary, state: SessionState, attention: boolean) => boolean
): ActivitySection[] {
  const needsYou: { session: SessionSummary; rank: number }[] = []
  const working: SessionSummary[] = []
  const done: SessionSummary[] = []
  let nextExpiry: number | undefined
  const rest: SessionSummary[] = []
  for (const session of sessions) {
    const state = sessionState(session, background(session))
    // A failed Turn is news until read, as its mark is (GEN-290); a waiting Request lasts until answered.
    const rank = state === 'failed' && !session.unread ? undefined : needsYouRank[state]
    if (include && !include(session, state, rank !== undefined)) continue
    if (workingStates.has(state)) working.push(session)
    else if (grouping.attention && rank !== undefined) needsYou.push({ session, rank })
    else if (state === 'done') {
      const expiry = session.unread ? undefined : markExpiresAt(session.lastActivityAtMs, readAt?.(session))
      if (expiry !== undefined && expiry <= now) rest.push(session)
      else {
        done.push(session)
        if (expiry !== undefined && (nextExpiry === undefined || expiry < nextExpiry)) nextExpiry = expiry
      }
    } else rest.push(session)
  }
  working.sort(byTurnStart)
  rest.sort(byActivity)
  const sections: ActivitySection[] = []
  if (needsYou.length)
    sections.push({
      id: 'needs-you',
      label: activityLabels.needsYou,
      count: needsYou.length,
      sessions: needsYou
        .sort((a, b) => a.rank - b.rank || byActivity(a.session, b.session))
        .map(({ session }) => session)
    })
  if (working.length)
    sections.push({ id: 'working', label: activityLabels.working, count: working.length, sessions: working })
  if (done.length)
    sections.push({
      id: 'done',
      label: activityLabels.done,
      count: done.length,
      sessions: done.sort(byActivity),
      nextExpiry
    })
  if (!grouping.lastActivity) {
    if (rest.length) sections.push({ id: 'recent', label: activityLabels.recent, sessions: rest })
    return sections
  }
  // Last activity: the rest by local calendar day, newest day first. Activity dated after today
  // (a clock set back) counts as today.
  let day: ActivitySection | undefined
  let start = todayStartMs
  for (const session of rest) {
    // Already newest first, so only crossing midnight requires another calendar conversion.
    if (!day || session.lastActivityAtMs < start) {
      start = Math.min(localDayStart(session.lastActivityAtMs), todayStartMs)
      day = { id: `day-${start}`, label: activityDateLabel(start, todayStartMs), sessions: [] }
      sections.push(day)
    }
    day.sessions.push(session)
  }
  return sections
}
