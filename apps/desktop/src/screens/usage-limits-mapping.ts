import type { ProviderInstance } from '@/app-source/provider-source'
import type {
  ProviderUsageView,
  UsageMeterView,
  UsageView,
  UsageWindowView
} from '@/components/usage/usage-limits-view'
import type { ProviderUsageLimits } from '@/generated/contracts'
import {
  allModelsLabel,
  incompleteRefreshLabel,
  noPlanLimitsLabel,
  planLabel,
  refillLabel,
  usageUpdatedLabel,
  usageWindowLabel
} from '../components/usage/usage-limits-wording.ts'
import { providerMark } from './provider-mapping.ts'

const MINUTE = 60_000

const kindOrder = { session: 0, weekly: 1, monthly: 2, other: 3 }

/**
 * The popover and Settings cards from the engine's plan limits (GEN-113). Accounts of one provider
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
    const windows = new Map<string, { order: number; meters: (UsageMeterView & { bucket: string | null })[] }>()
    const notices: string[] = []
    for (const account of accounts) {
      const name = instances.find((instance) => instance.id === account.providerInstance)?.name
      const failure = account.unavailable
      if (failure) {
        const detail = failure.kind === 'unsupported' ? noPlanLimitsLabel : failure.message
        const age = account.windows.length ? usageUpdatedLabel(false, account.checkedAtMs ?? 0, nowMs) : undefined
        notices.push(
          [several ? (name ?? account.providerInstance) : undefined, detail, age].filter(Boolean).join(' · ')
        )
      }
      for (const window of account.windows) {
        const label = usageWindowLabel(window.kind, window.windowDurationMins)
        const card = windows.get(label) ?? { order: kindOrder[window.kind], meters: [] }
        // Past its reset the window has refilled; the next read brings its new numbers. Until then it
        // reads full, without a stale refill time, and never as nearly spent.
        const resetsAtMs = window.resetsAtMs !== null && window.resetsAtMs > nowMs ? window.resetsAtMs : null
        if (resetsAtMs !== null) {
          nextResetAtMs = Math.min(nextResetAtMs ?? resetsAtMs, resetsAtMs)
        }
        const expired = window.resetsAtMs !== null && resetsAtMs === null
        // A failed provider read cannot confirm a new allowance.
        if (expired && failure) continue
        const elapsed =
          resetsAtMs !== null && window.windowDurationMins
            ? 1 - (resetsAtMs - nowMs) / (window.windowDurationMins * MINUTE)
            : undefined
        card.meters.push({
          id: JSON.stringify([account.providerInstance, window.id]),
          bucket: window.scope === null ? null : window.id,
          label: [several ? name : undefined, window.scope ?? undefined].filter(Boolean).join(' · ') || undefined,
          ...(failure ? { stale: true } : {}),
          left: expired ? 1 : 1 - window.usedPercent / 100,
          resetLabel: resetsAtMs !== null ? refillLabel(resetsAtMs, nowMs) : undefined,
          elapsed: elapsed === undefined ? undefined : Math.min(Math.max(elapsed, 0), 1)
        })
        windows.set(label, card)
      }
    }
    const plans = [...new Set(accounts.flatMap((account) => (account.plan ? [planLabel(account.plan)] : [])))]
    return {
      provider: providerMark(provider),
      plan: plans.length ? plans.join(', ') : undefined,
      windows: [...windows]
        .sort(([, a], [, b]) => a.order - b.order)
        .map(([label, card]): UsageWindowView => {
          // A window with a model-scoped meter names the unscoped one too.
          const meters = card.meters.map(({ bucket, ...meter }) => {
            if (card.meters.length === 1) return meter
            const duplicate = card.meters.some((other) => other.label === meter.label && other.bucket !== bucket)
            const label = meter.label ?? allModelsLabel
            return { ...meter, label: duplicate && bucket ? `${label} · ${bucket}` : label }
          })
          // The card's figure pools accounts of one scope, the account-wide one when there is one: a
          // model-only window is a limit of its own, never averaged in (T3 Code pools only accounts).
          // Without an account-wide one, as Antigravity meters each model family apart, it is the
          // scope with the least left.
          // A display name can cover several independent buckets on the same account.
          const buckets = new Map<string | null, number[]>()
          for (const { bucket, left } of card.meters) buckets.set(bucket, [...(buckets.get(bucket) ?? []), left])
          const pooled = [...(buckets.has(null) ? [buckets.get(null)!] : buckets.values())].map(
            (shares) => shares.reduce((sum, share) => sum + share, 0) / shares.length
          )
          return {
            label,
            left: Math.min(...pooled),
            lowest: Math.min(...meters.map((meter) => meter.left)),
            meters
          }
        }),
      unavailable: notices.join(' · ') || undefined
    }
  })

  const reading = limits.some((entry) => entry.reading)
  const incomplete = limits.some((entry) => entry.unavailable?.kind === 'readFailed')
  const times = limits.flatMap((entry) =>
    entry.checkedAtMs && entry.unavailable?.kind !== 'unsupported' ? [entry.checkedAtMs] : []
  )
  const checked = times.length ? Math.min(...times) : 0
  return {
    providers,
    nextResetAtMs,
    updatedLabel: incomplete && !reading ? incompleteRefreshLabel : usageUpdatedLabel(reading, checked, nowMs)
  }
}
