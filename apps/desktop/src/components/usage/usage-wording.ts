// The words and number formats of the Settings Usage page (GEN-210). Numbers come from the engine;
// costs are API-equivalent estimates and are always worded as estimates.
import type { UsageMetric, UsagePeriodId, UsageSourceNoticeView, UsageTab, UsageTypeSplit } from './usage-page-view'

const currency = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', minimumFractionDigits: 2 })
const integer = new Intl.NumberFormat('en-US')
const dayFormat = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric' })
const hourFormat = new Intl.DateTimeFormat('en-US', { hour: 'numeric' })

export const formatUsd = (value: number) => currency.format(value)
export const formatCount = (value: number) => integer.format(Math.round(value))
export const formatPercent = (share: number) => `${Math.round(share * 100)}%`

/** Compact token counts, as T3 Code writes them: 950, 12.4K, 3.1M. */
export function formatTokens(value: number) {
  const units: [number, string][] = [
    [1e12, 'T'],
    [1e9, 'B'],
    [1e6, 'M'],
    [1e3, 'K']
  ]
  for (const [size, unit] of units) {
    if (Math.abs(value) < size) continue
    const scaled = value / size
    const digits = Math.abs(scaled) >= 100 ? 0 : Math.abs(scaled) >= 10 ? 1 : 2
    return `${Number(scaled.toFixed(digits))}${unit}`
  }
  return integer.format(Math.round(value))
}

/** An axis tick: whole dollars once the scale passes ten. */
export const formatUsdTick = (value: number, max: number) =>
  value === 0 ? '$0' : max >= 10 ? `$${integer.format(Math.round(value))}` : `$${value.toFixed(2)}`

export const formatMetric = (metric: UsageMetric, value: number) =>
  metric === 'cost' ? formatUsd(value) : formatTokens(value)

/** A bucket's start in local time: "Nov 22" for a day, "2 PM" for an hour. */
export const bucketLabel = (startMs: number, size: 'hour' | 'day') =>
  (size === 'hour' ? hourFormat : dayFormat).format(startMs)

export const tabChoices: { value: UsageTab; label: string }[] = [
  { value: 'cost', label: 'Cost' },
  { value: 'tokens', label: 'Tokens' },
  { value: 'limits', label: 'Limits' }
]

export const periodChoices: { value: UsagePeriodId; label: string }[] = [
  { value: 'past24Hours', label: '24 hours' },
  { value: 'past7Days', label: '7 days' },
  { value: 'past30Days', label: '30 days' },
  { value: 'past90Days', label: '90 days' }
]

export const tabsLabel = 'Usage view'
export const periodLabel = 'Usage period'
export const refreshHistoryLabel = 'Refresh usage'
export const readingLabel = 'Reading usage…'
export const retryLabel = 'Retry'
export const readFailedLabel = 'Usage history could not be read.'
export const rereadFailedLabel = 'Usage history could not be read again; the figures are from the last read.'

export const sessionsLabel = (count: number) => `${formatCount(count)} ${count === 1 ? 'session' : 'sessions'}`
const scanTime = new Intl.DateTimeFormat('en-US', {
  month: 'short',
  day: 'numeric',
  hour: 'numeric',
  minute: '2-digit'
})
export const lastScan = (ms: number) => `Last read ${scanTime.format(ms)}.`
export const historyCoverage =
  'Codex and Claude Code include local history from other apps. Antigravity and OpenCode include main agent usage reported in ByteBite Code only.'
export const apiEstimateLabel = 'API estimate'
export const estimateInfoLabel = 'About the estimate'

/** The info tooltip beside the total: what the estimate is and what it leaves out. */
export function estimateNote(unpricedTokens: number) {
  const note = 'Estimates use public API prices. Your bill may differ with subscriptions and discounts.'
  return unpricedTokens > 0 ? `${note} ${formatTokens(unpricedTokens)} tokens are excluded from this estimate.` : note
}

/** A provider's second line: its share of the measure, then the other measure. */
export function providerShareLabel(metric: UsageMetric, share: number, costUsd: number, tokens: number, unpriced = 0) {
  if (unpriced > 0 && unpriced === tokens)
    return metric === 'cost' ? `${formatTokens(tokens)} tokens` : `${formatPercent(share)} of tokens · Unpriced`
  return metric === 'cost'
    ? `${formatPercent(share)} of cost · ${formatTokens(tokens)} tokens`
    : `${formatPercent(share)} of tokens · ${formatUsd(costUsd)}`
}

export const chartTitle = (metric: UsageMetric, size: 'hour' | 'day') =>
  `${size === 'hour' ? 'Hourly' : 'Daily'} ${metric === 'cost' ? 'cost' : 'tokens'}`

export const noUsageLabel = 'No usage reported in this period.'
export const emptyPeriodLabel = 'No provider session history in this period.'

export const totalsTitle = 'Totals'
export const totalsLabels = {
  processed: 'Processed tokens',
  cached: 'Cached input',
  uncached: 'Uncached input',
  output: 'Output',
  savings: 'Cache savings'
}

export const typeTitle = (metric: UsageMetric) => (metric === 'cost' ? 'Cost by type' : 'Tokens by type')
export const typeLabels: Record<keyof UsageTypeSplit, string> = {
  input: 'Input',
  cacheRead: 'Cache read',
  cacheWrite: 'Cache write',
  output: 'Output'
}

export const breakdownTitle = 'Breakdown'
export const breakdownLabel = 'Usage breakdown'
export const breakdownChoices = (size: 'hour' | 'day') => [
  { value: 'model' as const, label: 'Model' },
  { value: 'time' as const, label: size === 'hour' ? 'Hour' : 'Day' }
]
export const columnLabels = {
  rank: '#',
  model: 'Model',
  cost: 'Cost',
  share: 'Share',
  tokens: 'Tokens',
  total: 'Total'
}
export const unpricedLabel = 'Unpriced'
export const unpricedNote = 'There is no reliable per-request price for these tokens.'

export const sourcesLabel = 'History sources'

/** A source that was not read completely, said plainly: what happened and what it means for the totals. */
export function sourceNotice({ provider, directory, state }: UsageSourceNoticeView) {
  if (state.kind === 'skippedPromptTurns') {
    const turns = state.count === 1 ? '1 turn' : `${formatCount(state.count)} turns`
    return `${provider.name} totals exclude ${turns} without a complete token count.`
  }
  if (state.kind === 'missing') return `${provider.name}: no session history at ${directory}.`
  if (state.kind === 'unreadable') return `${provider.name}: ${directory} could not be read (${state.message}).`
  const parts = [
    state.unreadableFiles > 0
      ? `${formatCount(state.unreadableFiles)} ${state.unreadableFiles === 1 ? 'file' : 'files'} could not be read`
      : undefined,
    state.malformedRecords > 0
      ? `${formatCount(state.malformedRecords)} ${state.malformedRecords === 1 ? 'record was' : 'records were'} skipped`
      : undefined
  ].filter(Boolean)
  return `${provider.name}: ${parts.join(' and ') || 'some history could not be read'}. Totals may be low.`
}
