// The words of the plan limit cards, shared by the status bar's popover and the Settings Usage page.
import type { UsageView } from './usage-limits-view'

const limitCheckLabels = {
  unchecked: 'Provider not checked yet.',
  checking: 'Checking provider…',
  ready: 'Waiting for plan limits…',
  missing: 'CLI not found. Check Settings → Providers.',
  'signed-out': 'Sign in from Settings → Providers.',
  incompatible: 'Incompatible CLI. Check Settings → Providers.',
  unsupported: 'Unsupported CLI. Check Settings → Providers.',
  failed: 'Provider check failed. Retry in Settings → Providers.'
}
export function limitCheckLabel(provider: string, status: keyof typeof limitCheckLabels) {
  return status === 'signed-out' && provider === 'Antigravity'
    ? 'Sign in to Antigravity in a terminal.'
    : limitCheckLabels[status]
}
export const readingLimitsLabel = 'Reading plan limits…'

export const noProviderLimitsLabel = 'No provider has reported plan limits yet.'

/** Read before a meter's refill time by assistive technology. */
export const refillsInLabel = 'Refills in'

export const incompleteRefreshLabel = 'Refresh incomplete'
export const awaitingRefreshLabel = 'Awaiting refresh'
export const refreshLimitsLabel = 'Refresh usage limits'

const MINUTE = 60_000

/** A share from 0 to 1 as a whole percentage. */
export const percent = (share: number) => Math.round(Math.min(Math.max(share, 0), 1) * 100)

/** The icon warns about a single meter even when its pooled card has plenty left. */
export function closestLimit(usage: UsageView) {
  let closest: { left: number; hint: string } | undefined
  for (const { provider, windows } of usage.providers) {
    for (const window of windows) {
      if (closest && closest.left <= window.lowest) continue
      const meter = window.meters.find((entry) => entry.left === window.lowest)
      const scope = meter?.label ? ` · ${meter.label} ·` : ''
      const suffix = meter?.stale ? ' · last known' : meter?.awaitingRefresh ? ' · awaiting refresh' : ''
      closest = {
        left: window.lowest,
        hint: `${provider.name} ${window.label.toLowerCase()}${scope} ${percent(window.lowest)}% left${suffix}`
      }
    }
  }
  return closest
}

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
