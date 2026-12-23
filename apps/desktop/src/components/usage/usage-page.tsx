import { ArrowRotateCwIcon, InfoIcon } from '@/components/ui/icons'
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import { dotClass, UsageChart } from './usage-chart'
import { UsageLimitProviders, useUsageLimits } from './usage-limit-cards'
import { refreshLimitsLabel } from './usage-limits-wording'
import type { UsageView } from './usage-limits-view'
import type { UsageHistoryPanelView, UsageHistoryView, UsageMetric, UsagePeriodId, UsageTab } from './usage-page-view'
import { UsageShareBar } from './usage-share-bar'
import {
  apiEstimateLabel,
  breakdownChoices,
  breakdownLabel,
  breakdownTitle,
  bucketLabel,
  chartTitle,
  claudeSubagentNote,
  columnLabels,
  costLabel,
  emptyPeriodLabel,
  estimateInfoLabel,
  estimateNote,
  formatMetric,
  formatPercent,
  formatTokens,
  formatUsd,
  historyCoverage,
  lastScan,
  noUsageLabel,
  periodChoices,
  periodLabel,
  pricingCoverage,
  providerShareLabel,
  readFailedLabel,
  readingLabel,
  refreshHistoryLabel,
  reportedLabel,
  rereadFailedLabel,
  retryLabel,
  sessionsLabel,
  sourceNotice,
  sourcesLabel,
  tabChoices,
  tabsLabel,
  totalsLabels,
  totalsTitle,
  typeTitle,
  unpricedLabel,
  unpricedNote
} from './usage-wording'

type UsagePageProps = {
  history: UsageHistoryPanelView
  /** The plan limits, or how to word them at a moment so refill times count down. */
  limits: UsageView | ((nowMs: number) => UsageView)
  /** The first history tab opened on this visit. */
  onOpen?: () => void
  onPeriodChange: (period: UsagePeriodId) => void
  onRefreshHistory: () => void
  onRefreshLimits?: (reason: 'open' | 'manual') => void
  /** Held while Limits shows, so the engine keeps the limits fresh meanwhile; returns the release. */
  watchLimits?: () => () => void
  /** The tab shown first. T3 Code opens on Limits. */
  defaultTab?: UsageTab
}

/**
 * The Settings Usage page, after T3 Code's (GEN-210): Cost and Tokens from the providers' own
 * session history over a chosen period, and Limits, the plan limit cards the status bar's popover
 * shows. Costs are API-equivalent estimates and say so.
 */
export function UsagePage({
  history,
  limits,
  onOpen,
  onPeriodChange,
  onRefreshHistory,
  onRefreshLimits,
  watchLimits,
  defaultTab = 'limits'
}: UsagePageProps) {
  const [tab, setTab] = useState<UsageTab>(defaultTab)
  useEffect(() => {
    // Fresh limits too, read once; the five-minute refresh runs while Limits shows (usage-limits spec).
    onRefreshLimits?.('open')
    // Read once per visit to the page.
  }, [])
  const openedHistory = useRef(false)
  useEffect(() => {
    if (tab === 'limits' || openedHistory.current) return
    openedHistory.current = true
    onOpen?.()
  }, [tab, onOpen])
  const showingLimits = tab === 'limits'
  const limitsView = useUsageLimits(showingLimits ? limits : { providers: [] }, showingLimits)
  useEffect(() => (showingLimits ? watchLimits?.() : undefined), [showingLimits, watchLimits])
  return (
    <div data-slot="usage-page" className="@container flex flex-col gap-8">
      <div className="flex flex-wrap items-center gap-3">
        <Choice label={tabsLabel} value={tab} choices={tabChoices} onChange={setTab} />
        <div className="ml-auto flex items-center gap-2">
          {showingLimits ? (
            limitsView.updatedLabel ? (
              <span className="text-xs text-muted-foreground">{limitsView.updatedLabel}</span>
            ) : null
          ) : (
            <Choice label={periodLabel} value={history.period} choices={periodChoices} onChange={onPeriodChange} />
          )}
          {showingLimits ? (
            onRefreshLimits ? (
              <IconButton label={refreshLimitsLabel} onClick={() => onRefreshLimits('manual')}>
                <ArrowRotateCwIcon />
              </IconButton>
            ) : null
          ) : (
            <IconButton label={refreshHistoryLabel} onClick={onRefreshHistory} disabled={history.reading}>
              {history.reading ? <PendingIcon /> : <ArrowRotateCwIcon />}
            </IconButton>
          )}
        </div>
      </div>
      {showingLimits ? (
        <div className="text-xs">
          <UsageLimitProviders usage={limitsView} columns />
        </div>
      ) : (
        <HistoryPanel history={history} metric={tab} onRetry={onRefreshHistory} />
      )}
    </div>
  )
}

function Choice<T extends string>({
  label,
  value,
  choices,
  onChange
}: {
  label: string
  value: T
  choices: { value: T; label: string }[]
  onChange: (value: T) => void
}) {
  return (
    <ToggleGroup
      type="single"
      aria-label={label}
      value={value}
      onValueChange={(next) => {
        const choice = choices.find((candidate) => candidate.value === next)
        if (choice) onChange(choice.value)
      }}
    >
      {choices.map((choice) => (
        <ToggleGroupItem key={choice.value} value={choice.value}>
          {choice.label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

function HistoryPanel({
  history,
  metric,
  onRetry
}: {
  history: UsageHistoryPanelView
  metric: UsageMetric
  onRetry: () => void
}) {
  const view = history.history
  if (!view) {
    if (history.error && !history.reading)
      return <ReadError message={`${readFailedLabel} ${history.error}`} onRetry={onRetry} />
    return (
      <p role="status" className="flex items-center gap-2 text-row text-muted-foreground">
        <PendingIcon />
        {readingLabel}
      </p>
    )
  }
  return (
    <div aria-busy={history.reading} className="flex flex-col gap-8">
      {history.error && !history.reading ? (
        <ReadError message={`${rereadFailedLabel} ${history.error}`} onRetry={onRetry} />
      ) : null}
      {view.sources.length ? (
        <ul aria-label={sourcesLabel} className="flex flex-col gap-1 text-xs">
          {view.sources.map((source) => (
            <li
              key={`${source.provider.name}:${source.directory}`}
              data-source-state={source.state.kind}
              className={source.state.kind === 'missing' ? 'text-muted-foreground' : 'text-status-warning-text'}
            >
              {sourceNotice(source)}
            </li>
          ))}
        </ul>
      ) : null}
      <div className="flex flex-col gap-4">
        <p className="text-xs text-muted-foreground">
          {view.scannedAtMs !== undefined ? `${lastScan(view.scannedAtMs)} ` : null}
          {historyCoverage}
        </p>
        <HistorySummary view={view} metric={metric} />
      </div>
      {view.tokens.total > 0 ? (
        <>
          <Totals view={view} metric={metric} />
          {metric === 'cost' ? (
            view.unpricedTokens < view.tokens.total && (
              <UsageShareBar title={typeTitle('cost')} split={view.costByType} format={formatUsd} />
            )
          ) : (
            <UsageShareBar title={typeTitle('tokens')} split={view.tokens} format={formatTokens} />
          )}
          <Breakdown view={view} metric={metric} />
        </>
      ) : null}
    </div>
  )
}

function ReadError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex items-center gap-3">
      <p className="min-w-0 flex-1 text-row text-destructive">{message}</p>
      <Button variant="outline" size="sm" onClick={onRetry}>
        {retryLabel}
      </Button>
    </div>
  )
}

function HistorySummary({ view, metric }: { view: UsageHistoryView; metric: UsageMetric }) {
  const providers = [...view.providers.entries()].sort(([, a], [, b]) =>
    metric === 'cost' ? b.costUsd - a.costUsd || b.tokens - a.tokens : b.tokens - a.tokens
  )
  const empty = view.tokens.total === 0 && view.sessions === 0
  const unpriced = view.tokens.total > 0 && view.tokens.total === view.unpricedTokens
  const incomplete = view.sources.some((source) => source.state.kind !== 'missing')
  const showChart = view.tokens.total > 0 && !(metric === 'cost' && unpriced)
  return (
    <section className={cn('grid gap-8', showChart && '@xl:grid-cols-[minmax(0,15rem)_minmax(0,1fr)]')}>
      <div className="flex min-w-0 flex-col gap-4">
        <div className="flex flex-col gap-1">
          <span data-slot="usage-total" className="text-title leading-none font-medium text-foreground tabular-nums">
            {empty
              ? '—'
              : metric === 'cost'
                ? unpriced
                  ? unpricedLabel
                  : formatUsd(view.costUsd)
                : formatTokens(view.tokens.total)}
          </span>
          <span className="flex items-center gap-1 text-xs text-muted-foreground">
            {sessionsLabel(view.sessions)}
            {metric === 'cost' && !empty && !unpriced ? (
              <>
                {` · ${apiEstimateLabel(incomplete || view.unpricedTokens > 0)}`}
                <IconButton
                  label={estimateInfoLabel}
                  tooltip={estimateNote(view.unpricedTokens)}
                  size="2xs"
                  side="top"
                  className="text-muted-foreground"
                >
                  <InfoIcon />
                </IconButton>
              </>
            ) : null}
          </span>
        </div>
        {view.reportedUsd !== undefined && metric === 'cost' && (
          <p className="text-xs text-muted-foreground">
            {view.reportedUsd === 0
              ? 'Includes free requests.'
              : `${reportedLabel(view.reportedUsd)} · excluded from cost by type`}
          </p>
        )}
        {view.unpricedTokens > 0 && (
          <p className="text-xs text-muted-foreground">{pricingCoverage(view.tokens.total, view.unpricedTokens)}</p>
        )}
        {empty ? <p className="text-row text-muted-foreground">{emptyPeriodLabel(incomplete)}</p> : null}
        {providers.map(([index, entry]) => (
          <div key={entry.provider.name} className="flex flex-col gap-1">
            <div className="flex items-baseline gap-2">
              <span className="flex min-w-0 flex-1 items-center gap-2 text-row text-foreground">
                <span
                  aria-hidden="true"
                  className={cn('size-2 shrink-0 rounded-full', dotClass[index % dotClass.length])}
                />
                <ProviderMark provider={entry.provider} />
                <span className="truncate">{entry.provider.name}</span>
              </span>
              <span className="shrink-0 text-row font-medium text-foreground tabular-nums">
                {metric === 'cost' && entry.tokens > 0 && entry.unpricedTokens === entry.tokens
                  ? unpricedLabel
                  : formatMetric(metric, metric === 'cost' ? entry.costUsd : entry.tokens)}
              </span>
            </div>
            <span className="text-xs text-muted-foreground tabular-nums">
              {sessionsLabel(entry.sessions)} ·{' '}
              {providerShareLabel(
                metric,
                metric === 'cost' ? entry.costShare : entry.tokenShare,
                entry.costUsd,
                entry.tokens,
                entry.unpricedTokens,
                entry.reportedUsd
              )}
              {metric === 'cost' && entry.reportedUsd !== undefined && ` · ${reportedLabel(entry.reportedUsd)}`}
            </span>
          </div>
        ))}
        {view.inactiveProviders?.map((provider) => (
          <div key={provider.name} className="flex flex-col gap-1">
            <span className="flex items-center gap-2 text-row text-foreground">
              <ProviderMark provider={provider} />
              {provider.name}
            </span>
            <span className="text-xs text-muted-foreground">{noUsageLabel}</span>
          </div>
        ))}
      </div>
      {!showChart ? null : (
        <section aria-label={chartTitle(metric, view.bucketSize)} className="flex min-w-0 flex-col gap-3">
          <h3 className="text-row font-medium text-foreground">{chartTitle(metric, view.bucketSize)}</h3>
          <UsageChart
            title={chartTitle(metric, view.bucketSize)}
            metric={metric}
            providers={view.providers}
            buckets={view.buckets}
            bucketSize={view.bucketSize}
          />
        </section>
      )}
    </section>
  )
}

function Totals({ view, metric }: { view: UsageHistoryView; metric: UsageMetric }) {
  const metrics: [string, string][] = [
    [totalsLabels.processed, formatTokens(view.tokens.total)],
    [totalsLabels.uncached, formatTokens(view.tokens.input)],
    [totalsLabels.cached, formatTokens(view.tokens.cacheRead)],
    [totalsLabels.written, formatTokens(view.tokens.cacheWrite)],
    [totalsLabels.output, formatTokens(view.tokens.output)],
    [totalsLabels.savings, view.tokens.total === view.unpricedTokens ? unpricedLabel : formatUsd(view.cacheSavingsUsd)]
  ]
  return (
    <section aria-label={totalsTitle} className="flex flex-col gap-3">
      <h3 className="text-row font-medium text-foreground">{totalsTitle}</h3>
      <dl className="grid grid-cols-2 gap-x-6 gap-y-4 @md:grid-cols-3 @2xl:grid-cols-6">
        {metrics.map(([label, value]) => (
          <div key={label} className="flex flex-col gap-1">
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="mt-auto text-row font-medium text-foreground tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
      {metric === 'tokens' && view.claudeSubagents && (
        <p className="text-xs text-muted-foreground tabular-nums">{claudeSubagentNote(view.claudeSubagents)}</p>
      )}
    </section>
  )
}

function Breakdown({ view, metric }: { view: UsageHistoryView; metric: UsageMetric }) {
  const [by, setBy] = useState<'model' | 'time'>('model')
  const choices = breakdownChoices(view.bucketSize)
  return (
    <section aria-label={breakdownTitle} className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <h3 className="flex-1 text-row font-medium text-foreground">{breakdownTitle}</h3>
        <Choice label={breakdownLabel} value={by} choices={choices} onChange={setBy} />
      </div>
      {by === 'model' ? <ModelTable view={view} metric={metric} /> : <TimeTable view={view} metric={metric} />}
    </section>
  )
}

function Header({ children, start }: { children: ReactNode; start?: boolean }) {
  return (
    <th
      scope="col"
      className={cn('pb-2 text-xs font-normal text-muted-foreground', start ? 'text-left' : 'pl-6 text-right')}
    >
      {children}
    </th>
  )
}

function ModelTable({ view, metric }: { view: UsageHistoryView; metric: UsageMetric }) {
  const models = metric === 'tokens' ? [...view.models].sort((a, b) => b.tokens - a.tokens) : view.models
  const value = (model: (typeof models)[number]) => (metric === 'cost' ? (model.costUsd ?? 0) : model.tokens)
  const peak = Math.max(0, ...models.map(value))
  const seriesOf = (name: string) =>
    Math.max(
      0,
      view.providers.findIndex((entry) => entry.provider.name === name)
    )
  const cost = (model: (typeof models)[number]) =>
    model.costUsd === undefined ? (
      <span title={unpricedNote} className="text-muted-foreground">
        {unpricedLabel}
      </span>
    ) : (
      <span className="whitespace-normal">{costLabel(model.costUsd, model.reportedUsd)}</span>
    )
  return (
    <table className="w-full text-row tabular-nums">
      <thead>
        <tr>
          <Header start>{columnLabels.rank}</Header>
          <th scope="col" className="w-full pb-2 pl-3 text-left text-xs font-normal text-muted-foreground">
            {columnLabels.model}
          </th>
          <Header>{metric === 'cost' ? columnLabels.cost : columnLabels.tokens}</Header>
          <Header>{columnLabels.share}</Header>
          <Header>{metric === 'cost' ? columnLabels.tokens : columnLabels.cost}</Header>
        </tr>
      </thead>
      <tbody>
        {models.map((model, index) => {
          const share = metric === 'cost' ? model.costShare : model.tokenShare
          return (
            <tr
              key={`${model.provider.name}:${model.model}`}
              data-model={model.model}
              className="align-top whitespace-nowrap"
            >
              <td className="py-2 text-xs text-muted-foreground">{index + 1}</td>
              <td className="py-2 pl-3 whitespace-normal">
                <span className="flex items-center gap-2 text-foreground">
                  <ProviderMark provider={model.provider} />
                  <span className="min-w-0 break-all">{model.model}</span>
                </span>
                {value(model) > 0 && peak > 0 ? (
                  <div aria-hidden="true" className="mt-1.5 h-0.5 max-w-48">
                    <div
                      className={cn(
                        'h-full min-w-2 rounded-full',
                        dotClass[seriesOf(model.provider.name) % dotClass.length]
                      )}
                      style={{ width: `${(value(model) / peak) * 100}%` }}
                    />
                  </div>
                ) : null}
              </td>
              <td className="py-2 pl-6 text-right text-foreground">
                {metric === 'cost' ? cost(model) : formatTokens(model.tokens)}
              </td>
              <td className="py-2 pl-6 text-right text-muted-foreground">
                {share === undefined ? '' : formatPercent(share)}
              </td>
              <td className="py-2 pl-6 text-right text-muted-foreground">
                {metric === 'cost' ? formatTokens(model.tokens) : cost(model)}
              </td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}

function bucketCost(bucket: UsageHistoryView['buckets'][number], view: UsageHistoryView) {
  const covered = view.providers.some(
    (_, i) => (bucket.tokensByProvider[i] ?? 0) > 0 && bucket.costByProvider[i] !== undefined
  )
  return covered ? formatUsd(bucket.costUsd) : '—'
}

function TimeTable({ view, metric }: { view: UsageHistoryView; metric: UsageMetric }) {
  // Newest first, and only the hours or days with usage.
  const rows = view.buckets.filter((bucket) => bucket.tokens > 0).reverse()
  const timeLabel = breakdownChoices(view.bucketSize)[1]?.label
  return (
    <table className="w-full text-row tabular-nums">
      <thead>
        <tr>
          <Header start>{timeLabel}</Header>
          {view.providers.map((entry) => (
            <Header key={entry.provider.name}>{entry.provider.name}</Header>
          ))}
          <Header>{columnLabels.total}</Header>
          <Header>{metric === 'cost' ? columnLabels.tokens : columnLabels.cost}</Header>
        </tr>
      </thead>
      <tbody>
        {rows.map((bucket) => (
          <tr key={bucket.startMs} className="whitespace-nowrap">
            <td className="py-2 text-foreground">{bucketLabel(bucket.startMs, view.bucketSize)}</td>
            {view.providers.map((entry, index) => (
              <td key={entry.provider.name} className="py-2 pl-6 text-right text-muted-foreground">
                {metric === 'cost' && bucket.costByProvider[index] === undefined
                  ? '—'
                  : formatMetric(
                      metric,
                      (metric === 'cost' ? bucket.costByProvider[index] : bucket.tokensByProvider[index]) ?? 0
                    )}
              </td>
            ))}
            <td className="py-2 pl-6 text-right text-foreground">
              {metric === 'cost' ? bucketCost(bucket, view) : formatTokens(bucket.tokens)}
            </td>
            <td className="py-2 pl-6 text-right text-muted-foreground">
              {metric === 'cost' ? formatTokens(bucket.tokens) : bucketCost(bucket, view)}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
