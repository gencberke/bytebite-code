import type { LimitNoticeView } from './limit-notice-view'

export const limitTitle = 'Usage limit reached'
/** The opening of a continuation that started by itself at the reset. */
export const limitAutomaticOpening = 'Resumed automatically after the usage limit reset.'

/** The reset line: when the Session resumes or the limit resets, or that the time is unknown. */
export function limitResetLine(view: LimitNoticeView): string {
  if (!view.resetLabel) return 'Reset time unknown.'
  if (view.autoResume) return `Resumes at ${view.resetLabel}.`
  return view.resetPassed ? `Reset at ${view.resetLabel}.` : `Resets at ${view.resetLabel}.`
}

/** The obstacle line, when an automatic resume did not start. */
export function limitObstacleLine(view: LimitNoticeView): string | undefined {
  return view.obstacle ? `Could not resume automatically: ${view.obstacle}` : undefined
}

/**
 * A reset instant in the reader's local time, as the app shows other times: the time alone today,
 * else the short date and time, with the year only when it is not this year.
 */
export function limitResetLabel(resetsAtMs: number, nowMs: number): string {
  const reset = new Date(resetsAtMs)
  const now = new Date(nowMs)
  const time = reset.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
  if (reset.toDateString() === now.toDateString()) return time
  const date = reset.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(reset.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' })
  })
  return `${date}, ${time}`
}
