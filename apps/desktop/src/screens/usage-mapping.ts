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
  for (const entry of limits) byProvider.set(entry.provider, [...(byProvider.get(entry.provider) ?? []), entry])

  const providers = [...byProvider].map(([provider, accounts]): ProviderUsageView => {
    const several = accounts.length > 1
    const windows = new Map<string, { order: number; meters: UsageMeterView[] }>()
    for (const account of accounts) {
      const name = instances.find((instance) => instance.id === account.providerInstance)?.name
      for (const window of account.windows) {
        const label = usageWindowLabel(window.kind, window.windowDurationMins)
        const card = windows.get(label) ?? { order: kindOrder[window.kind], meters: [] }
        const elapsed =
          window.resetsAtMs !== null && window.windowDurationMins
            ? 1 - (window.resetsAtMs - nowMs) / (window.windowDurationMins * MINUTE)
            : undefined
        card.meters.push({
          label: [several ? name : undefined, window.scope ?? undefined].filter(Boolean).join(' · ') || undefined,
          left: 1 - window.usedPercent / 100,
          resetLabel: window.resetsAtMs !== null ? refillLabel(window.resetsAtMs, nowMs) : undefined,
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
          const meters =
            card.meters.length > 1
              ? card.meters.map((meter) => ({ ...meter, label: meter.label ?? allModelsLabel }))
              : card.meters
          return { label, left: meters.reduce((sum, meter) => sum + meter.left, 0) / meters.length, meters }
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
    updatedLabel: usageUpdatedLabel(
      limits.some((entry) => entry.reading),
      checked,
      nowMs
    )
  }
}
