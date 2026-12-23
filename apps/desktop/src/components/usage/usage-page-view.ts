import type { ProviderView } from '@/components/session-list/session-list-view'

export type UsagePeriodId = 'past24Hours' | 'past7Days' | 'past30Days' | 'past90Days'

/** What the history tabs measure. */
export type UsageMetric = 'cost' | 'tokens'
export type UsageTab = UsageMetric | 'limits'

/** One value per kind of token, in tokens or in estimated USD. */
export type UsageTypeSplit = { input: number; cacheRead: number; cacheWrite: number; output: number }

/** One provider's share of the period. */
export type UsageProviderSummaryView = {
  provider: ProviderView
  sessions: number
  /** Estimated API-equivalent cost of its priced models. */
  costUsd: number
  reportedUsd?: number
  unpricedTokens?: number
  tokens: number
  /** Share of the period's cost and tokens, 0 to 1. */
  costShare: number
  tokenShare: number
}

/** One hour or local day of the period. Per-provider values follow `UsageHistoryView.providers`. */
export type UsageBucketView = {
  startMs: number
  costUsd: number
  tokens: number
  /** Empty buckets are zero. No price for reported usage is undefined. */
  costByProvider: (number | undefined)[]
  tokensByProvider: number[]
}

export type UsageModelView = {
  provider: ProviderView
  model: string
  tokens: number
  tokenShare: number
  /** Absent when the model has no price: its tokens count, its cost is unknown. */
  costUsd?: number
  reportedUsd?: number
  costShare?: number
}

/** A history source that could not be read completely (usage-history spec, Failure and partial states). */
export type UsageSourceNoticeView = {
  provider: ProviderView
  directory: string
  state:
    | { kind: 'missing' }
    | { kind: 'skippedPromptTurns'; count: number }
    | { kind: 'partial'; unreadableFiles: number; malformedRecords: number }
    | { kind: 'unreadable'; message: string }
}

/** The period's token use and estimated cost from the providers' own session history. */
export type UsageHistoryView = {
  scannedAtMs?: number
  bucketSize: 'hour' | 'day'
  sessions: number
  costUsd: number
  tokens: { total: number } & UsageTypeSplit
  /** Already included in the period's cache writes. */
  claudeSubagents?: {
    responses: number
    cacheWriteTokens: number
    resumedResponses: number
    resumedCacheWriteTokens: number
    largestResumedCacheWriteTokens: number
  }
  reportedUsd?: number
  costByType: UsageTypeSplit
  cacheSavingsUsd: number
  /** Tokens of models without a price, which add no cost. */
  unpricedTokens: number
  /** Providers with usage in the period, in the engine's order; each keeps its chart series. */
  providers: UsageProviderSummaryView[]
  inactiveProviders?: ProviderView[]
  buckets: UsageBucketView[]
  /** Ordered by cost, then tokens. */
  models: UsageModelView[]
  /** Sources that are missing, partial or unreadable. */
  sources: UsageSourceNoticeView[]
}

export type UsageHistoryPanelView = {
  period: UsagePeriodId
  /** Absent until the first read of the period finishes. */
  history?: UsageHistoryView
  reading: boolean
  error?: string
}
