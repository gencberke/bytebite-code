// The words and number formats of the Settings Usage page (GEN-210). Numbers come from the engine;
// costs are API-equivalent estimates and are always worded as estimates.
import type {
  UsageHistoryView,
  UsageMetric,
  UsagePeriodId,
  UsageSourceNoticeView,
  UsageTab,
  UsageTypeSplit
} from './usage-page-view'

const currency = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', minimumFractionDigits: 2 })
const tickAmount = new Intl.NumberFormat('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 10 })
const integer = new Intl.NumberFormat('en-US')
const dayFormat = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric' })
const hourFormat = new Intl.DateTimeFormat('en-US', { hour: 'numeric' })

export const formatUsd = (value: number) => (value > 0 && value < 0.005 ? '<$0.01' : currency.format(value))
export const formatCount = (value: number) => integer.format(Math.round(value))
export function formatPercent(share: number) {
  const rounded = Math.round(share * 100)
  if (rounded === 0 && share > 0) return '<1%'
  if (rounded === 100 && share < 1) return '>99%'
  return `${rounded}%`
}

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

/** Preserve distinct ticks even when the entire period costs less than a cent. */
export function formatUsdTick(value: number, max: number) {
  if (value === 0) return '$0'
  if (max >= 10) return `$${integer.format(Math.round(value))}`
  return `$${tickAmount.format(value)}`
}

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
  'Includes local provider history from other apps. Saved Antigravity and OpenCode turn totals fill gaps and stay unpriced.'
export const apiEstimateLabel = (partial: boolean) => (partial ? 'Partial API estimate' : 'API estimate')
export const pricingCoverage = (tokens: number, unpriced: number) =>
  `${formatPercent((tokens - unpriced) / tokens)} of tokens priced · ${formatTokens(unpriced)} unpriced`
export const estimateInfoLabel = 'About the estimate'

/** The info tooltip beside the total: what the estimate is and what it leaves out. */
export function estimateNote(unpricedTokens: number) {
  const note =
    'Uses provider-reported costs when available and standard API rates otherwise. Plan limits and subscription charges are separate.'
  return unpricedTokens > 0 ? `${note} ${formatTokens(unpricedTokens)} tokens are excluded from this estimate.` : note
}

/** A provider's second line: its share of the measure, then the other measure. */
export function providerShareLabel(
  metric: UsageMetric,
  share: number,
  costUsd: number,
  tokens: number,
  unpriced = 0,
  reportedUsd?: number
) {
  if (unpriced > 0 && unpriced === tokens)
    return metric === 'cost' ? `${formatTokens(tokens)} tokens` : `${formatPercent(share)} of tokens · Unpriced`
  const summary =
    metric === 'cost'
      ? `${formatPercent(share)} of cost · ${formatTokens(tokens)} tokens`
      : `${formatPercent(share)} of tokens · ${costLabel(costUsd, reportedUsd)}`
  return unpriced > 0 ? `${summary} · ${formatTokens(unpriced)} unpriced` : summary
}

export const chartTitle = (metric: UsageMetric, size: 'hour' | 'day') =>
  `${size === 'hour' ? 'Hourly' : 'Daily'} ${metric === 'cost' ? 'cost' : 'tokens'}`

export function costLabel(total: number, reported?: number) {
  if (reported === undefined) return formatUsd(total)
  if (reported === total) return reportedLabel(reported)
  return `${reportedLabel(reported)} + ${formatUsd(total - reported)} estimated`
}

export function reportedLabel(amount: number) {
  return amount === 0 ? 'Free' : `${formatUsd(amount)} reported`
}

export const noUsageLabel = 'No usage reported in this period.'
export const emptyPeriodLabel = (incomplete: boolean) =>
  incomplete ? 'No complete usage reports in this period.' : 'No provider session history in this period.'

const replies = (count: number) => `${formatCount(count)} ${count === 1 ? 'reply' : 'replies'}`

export function claudeSubagentNote(stats: NonNullable<UsageHistoryView['claudeSubagents']>) {
  const { responses, cacheWriteTokens, resumedResponses, resumedCacheWriteTokens, largestResumedCacheWriteTokens } = stats
  const total = `Cache writes include ${formatTokens(cacheWriteTokens)} tokens from Claude native subagents across ${replies(responses)}.`
  if (!resumedResponses) return total
  const share = cacheWriteTokens ? ` (${formatPercent(resumedCacheWriteTokens / cacheWriteTokens)})` : ''
  const largest = resumedResponses > 1 ? `, up to ${formatTokens(largestResumedCacheWriteTokens)} in one reply` : ''
  return `${total} After gaps of at least 5 minutes, ${replies(resumedResponses)} accounted for ${formatTokens(resumedCacheWriteTokens)} of those tokens${share}${largest}.`
}

export const totalsTitle = 'Totals'
export const totalsLabels = {
  processed: 'Processed tokens',
  cached: 'Cache read',
  written: 'Cache write',
  uncached: 'Input',
  output: 'Output',
  savings: 'Est. cache savings'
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
export const unpricedNote = 'The model rate or per-request usage is unavailable.'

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
