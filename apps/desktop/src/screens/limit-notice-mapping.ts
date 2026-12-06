import type { LimitNoticeView } from '@/components/session-timeline/limit-notice-view'
import { limitResetLabel } from '@/components/session-timeline/limit-notice-wording'
import type { SessionSummary, TurnOverview } from '@/generated/contracts'

/** A reset further past than this cannot be armed (the engine's rule, limit recovery spec). */
const maxOverdueMs = 24 * 60 * 60 * 1000

/**
 * The limit notice of a Turn the provider stopped at a usage limit, or nothing for any other Turn.
 * Only the Session's current limit offers actions; an earlier one is history.
 */
export function limitNoticeView(
  turn: TurnOverview,
  summary: SessionSummary | undefined,
  nowMs: number
): Omit<LimitNoticeView, 'details'> | undefined {
  if (turn.status !== 'failed' || !turn.limit) return undefined
  const current = summary?.limit?.turnId === turn.id ? summary.limit : undefined
  const reset = current?.autoResumeAtMs ?? current?.resetsAtMs ?? turn.limit.resetsAtMs
  const resetLabel = reset === undefined ? undefined : limitResetLabel(reset, nowMs)
  if (!current) return { resetLabel, autoResume: false, canArm: false, past: true }
  const autoResume = current.autoResumeAtMs !== undefined
  const settledAtMs = turn.settledAtMs ?? turn.startedAtMs
  const canArm = !autoResume && reset !== undefined && reset > settledAtMs && nowMs - reset <= maxOverdueMs
  return {
    resetLabel,
    resetPassed: reset !== undefined && reset <= nowMs,
    autoResume,
    canArm,
    obstacle: current.obstacle
  }
}
