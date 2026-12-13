import type { LimitNoticeView } from '@/components/session-timeline/limit-notice-view'
import { limitResetLabel } from '@/components/session-timeline/limit-notice-wording'
import type { SessionSummary, TurnOverview } from '@/generated/contracts'

/**
 * The limit notice of a Turn the provider stopped at a usage limit, or nothing for any other Turn.
 * Only the Session's current limit offers actions; an earlier one, or one in an archived Session,
 * which resumes nothing until restored, only shows its reset.
 */
export function limitNoticeView(
  turn: TurnOverview,
  summary: SessionSummary | undefined,
  nowMs: number
): LimitNoticeView | undefined {
  if (turn.status !== 'failed' || !turn.limit) return undefined
  const current = currentLimit(turn, summary)
  const reset = shownReset(turn, current)
  const resetLabel = reset === undefined ? undefined : limitResetLabel(reset, nowMs)
  const resetPassed = reset !== undefined && reset <= nowMs
  if (!current) return { resetLabel, resetPassed, autoResume: false, canArm: false, past: true }
  const autoResume = current.autoResumeAtMs !== undefined
  const settledAtMs = turn.settledAtMs ?? turn.startedAtMs
  // Resume at reset waits for a reset still ahead; after it, Resume does the same at once.
  const canArm = !autoResume && reset !== undefined && reset > settledAtMs && reset > nowMs
  return {
    resetLabel,
    resetPassed,
    autoResume,
    canArm,
    pausedQueue: summary?.queue.paused && summary.queue.entries.length > 0,
    obstacle: current.obstacle
  }
}

/**
 * When the notice next changes by itself: at the reset, which ends Resume at reset and turns
 * "Resets at" into "Reset at", or at local midnight, which can change the reset's date label.
 * Without a reset it never changes by itself.
 */
export function limitNoticeChangesAtMs(
  turn: TurnOverview,
  summary: SessionSummary | undefined,
  nowMs: number
): number | undefined {
  if (turn.status !== 'failed' || !turn.limit) return undefined
  const reset = shownReset(turn, currentLimit(turn, summary))
  if (reset === undefined) return undefined
  const midnight = new Date(nowMs)
  midnight.setHours(24, 0, 0, 0)
  return reset > nowMs ? Math.min(reset, midnight.getTime()) : midnight.getTime()
}

function currentLimit(turn: TurnOverview, summary: SessionSummary | undefined) {
  return summary?.limit?.turnId === turn.id && !summary.archive ? summary.limit : undefined
}

/** The armed resume, else the Session's current reset, else the Turn's own. */
function shownReset(turn: TurnOverview, current: SessionSummary['limit'] | undefined): number | undefined {
  return current?.autoResumeAtMs ?? current?.resetsAtMs ?? turn.limit?.resetsAtMs
}
