// The words of the status bar's Usage popover (GEN-113). Numbers come from the provider.

const MINUTE = 60_000

/** How long until `atMs`, compactly: "3d 9h", "1h 38m", "12m". */
export function refillLabel(atMs: number, nowMs: number) {
  const minutes = Math.max(0, Math.ceil((atMs - nowMs) / MINUTE))
  const days = Math.floor(minutes / 1440)
  const hours = Math.floor((minutes % 1440) / 60)
  if (days > 0) return `${days}d ${hours}h`
  if (hours > 0) return `${hours}h ${minutes % 60}m`
  return `${minutes}m`
}

/** A plan window by its kind, or by its length when the provider gives no kind. */
export function usageWindowLabel(kind: 'session' | 'weekly' | 'monthly' | 'other', durationMins: number | null) {
  if (kind === 'session') return 'Session'
  if (kind === 'weekly') return 'Weekly'
  if (kind === 'monthly') return 'Monthly'
  if (!durationMins) return 'Limit'
  return durationMins % 1440 === 0
    ? `${durationMins / 1440}-day`
    : durationMins % 60 === 0
      ? `${durationMins / 60}-hour`
      : `${durationMins}-minute`
}

/** The unscoped meter beside a model's own, as Claude reports a week for all models and for one. */
export const allModelsLabel = 'All models'

/** The plan as the provider reports it, capitalized: "plus" reads "Plus". */
export const planLabel = (plan: string) => plan.charAt(0).toUpperCase() + plan.slice(1)

export const noPlanLimitsLabel = 'No plan limits for this account.'

/** When the limits were last read, or that a read is running. */
export function usageUpdatedLabel(reading: boolean, checkedAtMs: number, nowMs: number) {
  if (reading) return 'Updating'
  if (!checkedAtMs) return undefined
  return nowMs - checkedAtMs < MINUTE ? 'Updated just now' : `Updated ${refillLabel(nowMs, checkedAtMs)} ago`
}
