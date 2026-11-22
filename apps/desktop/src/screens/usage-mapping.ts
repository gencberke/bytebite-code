import type { ProviderInstance } from '@/app-source/provider-source'
import type {
  ProviderUsageView,
  UsageMeterView,
  UsageView,
  UsageWindowView
} from '@/components/status-bar/status-bar-view'
import type { ProviderUsageLimits } from '@/generated/contracts'
import {
  allModelsLabel,
  noPlanLimitsLabel,
  planLabel,
  refillLabel,
  usageUpdatedLabel,
  usageWindowLabel
} from '../components/status-bar/usage-wording.ts'
import { providerMark } from './provider-mapping.ts'

const MINUTE = 60_000

const kindOrder = { session: 0, weekly: 1, monthly: 2, other: 3 }

/**
 * The status bar's Usage popover from the engine's plan limits (GEN-113). Accounts of one provider
 * share a card per window, one meter each, as in T3 Code's Limits view; the card's figure is what
 * is left across them. Numbers come only from the provider (usage-limits spec).
 */
export function usageView(
  limits: ProviderUsageLimits[],
  instances: Pick<ProviderInstance, 'id' | 'name'>[],
  nowMs: number
): UsageView {
  const byProvider = new Map<string, ProviderUsageLimits[]>()
  // A stable order: the source moves an entry to the end whenever its read lands.
  const ordered = [...limits].sort((a, b) => a.providerInstance.localeCompare(b.providerInstance))
  for (const entry of ordered) byProvider.set(entry.provider, [...(byProvider.get(entry.provider) ?? []), entry])

  let nextResetAtMs: number | undefined
  const providers = [...byProvider].map(([provider, accounts]): ProviderUsageView => {
    const several = accounts.length > 1
    const windows = new Map<string, { order: number; meters: (UsageMeterView & { scoped: boolean })[] }>()
    for (const account of accounts) {
      const name = instances.find((instance) => instance.id === account.providerInstance)?.name
      for (const window of account.windows) {
        const label = usageWindowLabel(window.kind, window.windowDurationMins)
        const card = windows.get(label) ?? { order: kindOrder[window.kind], meters: [] }
        // Past its reset the window has refilled; the next read brings its new numbers. Until then it
        // reads full, without a stale refill time, and never as nearly spent.
        const resetsAtMs = window.resetsAtMs !== null && window.resetsAtMs > nowMs ? window.resetsAtMs : null
        if (resetsAtMs !== null && window.usedPercent > 0) {
          nextResetAtMs = Math.min(nextResetAtMs ?? resetsAtMs, resetsAtMs)
        }
        const expired = window.resetsAtMs !== null && resetsAtMs === null
        const elapsed =
          resetsAtMs !== null && window.windowDurationMins
            ? 1 - (resetsAtMs - nowMs) / (window.windowDurationMins * MINUTE)
            : undefined
        card.meters.push({
          scoped: window.scope !== null,
          label: [several ? name : undefined, window.scope ?? undefined].filter(Boolean).join(' · ') || undefined,
          left: expired ? 1 : 1 - window.usedPercent / 100,
          resetLabel: resetsAtMs !== null ? refillLabel(resetsAtMs, nowMs) : undefined,
          elapsed: elapsed === undefined ? undefined : Math.min(Math.max(elapsed, 0), 1)
        })
        windows.set(label, card)
      }
    }
    const plans = [...new Set(accounts.flatMap((account) => (account.plan ? [planLabel(account.plan)] : [])))]
    const unavailable = accounts.find((account) => account.windows.length === 0 && account.unavailable)?.unavailable
    return {
      provider: providerMark(provider),
      plan: plans.length ? plans.join(', ') : undefined,
      windows: [...windows]
        .sort(([, a], [, b]) => a.order - b.order)
        .map(([label, card]): UsageWindowView => {
          // A window with a model-scoped meter names the unscoped one too.
          const meters = card.meters.map(({ scoped: _, ...meter }) =>
            card.meters.length > 1 ? { ...meter, label: meter.label ?? allModelsLabel } : meter
          )
          // The card's figure pools accounts of one scope, the account-wide one when there is one: a
          // model-only window is a limit of its own, never averaged in (T3 Code pools only accounts).
          const pooled = card.meters.some((meter) => !meter.scoped)
            ? card.meters.filter((meter) => !meter.scoped)
            : card.meters
          return {
            label,
            left: pooled.reduce((sum, meter) => sum + meter.left, 0) / pooled.length,
            lowest: Math.min(...meters.map((meter) => meter.left)),
            meters
          }
        }),
      unavailable:
        unavailable?.kind === 'unsupported'
          ? noPlanLimitsLabel
          : unavailable?.kind === 'readFailed'
            ? unavailable.message
            : undefined
    }
  })

  const checked = Math.max(0, ...limits.map((entry) => entry.checkedAtMs ?? 0))
  return {
    providers,
    nextResetAtMs,
    updatedLabel: usageUpdatedLabel(
      limits.some((entry) => entry.reading),
      checked,
      nowMs
    )
  }
}
