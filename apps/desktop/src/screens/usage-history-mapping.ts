import type { UsageHistoryState } from '@/app-source/usage-history-source'
import type {
  UsageHistoryPanelView,
  UsageHistoryView,
  UsageSourceNoticeView,
  UsageTypeSplit
} from '@/components/usage/usage-page-view'
import type { UsageCostSplit, UsageHistory, UsageTokenTotals } from '@/generated/contracts'
import { providerMark } from './provider-mapping.ts'

const share = (part: number, whole: number) => (whole > 0 ? part / whole : 0)

const tokenTypes = (tokens: UsageTokenTotals): UsageTypeSplit => ({
  input: tokens.inputTokens,
  cacheRead: tokens.cacheReadTokens,
  cacheWrite: tokens.cacheWriteTokens,
  output: tokens.outputTokens
})

const costTypes = (cost: UsageCostSplit): UsageTypeSplit => ({
  input: cost.inputUsd,
  cacheRead: cost.cacheReadUsd,
  cacheWrite: cost.cacheWriteUsd,
  output: cost.outputUsd
})

/**
 * The Settings Usage page from the engine's history read (GEN-210, usage-history spec). Numbers
 * pass through unchanged; shares are derived from them. Configured providers with no records stay in the
 * summary but never contribute chart series or zero-dollar estimates.
 */
export function usageHistoryView(history: UsageHistory, configured: string[] = []): UsageHistoryView {
  const { totals } = history
  const active = history.providers.filter((entry) => entry.sessions > 0 || entry.totals.tokens.totalTokens > 0)
  const sources = history.providers.flatMap((entry) => {
    const provider = providerMark(entry.provider)
    const notices = entry.sources.flatMap((source): UsageSourceNoticeView[] =>
      source.state.kind === 'complete' ? [] : [{ provider, directory: source.directory, state: source.state }]
    )
    if (entry.skippedPromptTurns) {
      notices.push({ provider, directory: '', state: { kind: 'skippedPromptTurns', count: entry.skippedPromptTurns } })
    }
    return notices
  })
  return {
    bucketSize: history.bucketSize,
    scannedAtMs: history.scannedAtMs,
    sessions: history.providers.reduce((sum, entry) => sum + entry.sessions, 0),
    costUsd: totals.costUsd,
    tokens: { total: totals.tokens.totalTokens, ...tokenTypes(totals.tokens) },
    claudeSubagents: history.claudeSubagents,
    costByType: costTypes(totals.costByType),
    reportedUsd: totals.costByType.reportedUsd,
    cacheSavingsUsd: totals.cacheSavingsUsd,
    unpricedTokens: totals.unpricedTokens,
    inactiveProviders: [...new Set(configured)]
      .filter((name) => !active.some((entry) => entry.provider === name))
      .map(providerMark),
    providers: active.map((entry) => ({
      provider: providerMark(entry.provider),
      sessions: entry.sessions,
      costUsd: entry.totals.costUsd,
      reportedUsd: entry.totals.costByType.reportedUsd,
      unpricedTokens: entry.totals.unpricedTokens,
      tokens: entry.totals.tokens.totalTokens,
      costShare: share(entry.totals.costUsd, totals.costUsd),
      tokenShare: share(entry.totals.tokens.totalTokens, totals.tokens.totalTokens)
    })),
    buckets: history.buckets.map((bucket) => {
      const byProvider = active.map((entry) => bucket.providers.find((part) => part.provider === entry.provider))
      return {
        startMs: bucket.startMs,
        costUsd: bucket.costUsd,
        tokens: bucket.tokens.totalTokens,
        costByProvider: byProvider.map((part) => (part ? (part.costUsd ?? undefined) : 0)),
        tokensByProvider: byProvider.map((part) => part?.tokens.totalTokens ?? 0)
      }
    }),
    models: history.models.map((model) => ({
      provider: providerMark(model.provider),
      model: model.model,
      tokens: model.tokens.totalTokens,
      tokenShare: share(model.tokens.totalTokens, totals.tokens.totalTokens),
      costUsd: model.costUsd ?? undefined,
      reportedUsd: model.costByType?.reportedUsd,
      costShare: model.costUsd === null ? undefined : share(model.costUsd, totals.costUsd)
    })),
    sources
  }
}

export function usageHistoryPanelView(state: UsageHistoryState, configured: string[] = []): UsageHistoryPanelView {
  return {
    period: state.period,
    history: state.history ? usageHistoryView(state.history, configured) : undefined,
    reading: state.reading,
    error: state.error
  }
}
