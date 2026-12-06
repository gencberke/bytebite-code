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
): Omit<LimitNoticeView, 'details'> | undefined {
  if (turn.status !== 'failed' || !turn.limit) return undefined
  const current = summary?.limit?.turnId === turn.id && !summary.archive ? summary.limit : undefined
  const reset = current?.autoResumeAtMs ?? current?.resetsAtMs ?? turn.limit.resetsAtMs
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
    obstacle: current.obstacle
  }
}
