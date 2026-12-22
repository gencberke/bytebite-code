import { memo, useState } from 'react'
import { Button } from '@/components/ui/button'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { ProviderMarkId } from '@/components/session-list/session-list-view'
import { cn } from '@/lib/class-names'
import { CRITICAL_LEFT, useUsageLimits } from '@/components/usage/usage-limit-cards'
import { percent } from '@/components/usage/usage-limits-wording'
import { formatTokens, formatUsd, bucketLabel, formatMetric, unpricedLabel } from '@/components/usage/usage-wording'
import type { UsageMetric } from '@/components/usage/usage-page-view'
import type { DashboardView } from './dashboard-view'

const series: Record<ProviderMarkId, string> = {
  antigravity: 'text-usage-antigravity',
  claude: 'text-usage-claude',
  codex: 'text-usage-codex',
  opencode: 'text-usage-opencode'
}

export const DashboardUsage = memo(function DashboardUsage({
  usage: limits,
  history,
  usageError,
  retry
}: Pick<DashboardView, 'usage' | 'history' | 'usageError'> & {
  retry: () => void
}) {
  const usage = useUsageLimits(limits, true)
  const [metric, setMetric] = useState<UsageMetric>('cost')
  const columns = [...new Set(usage.providers.flatMap((p) => p.windows.map((w) => w.label)))]
  const values = history?.buckets.map((b) => (metric === 'cost' ? b.costUsd : b.tokens)) ?? []
  const unpriced = history && history.tokens.total > 0 && history.tokens.total === history.unpricedTokens
  const max = Math.max(0, ...values)
  return (
    <section aria-label="Usage" className="surface-inset flex min-w-0 flex-col gap-3 p-4 text-xs text-muted-foreground">
      <header className="flex items-center justify-between gap-2">
        <h2 className="text-label text-foreground">Usage</h2>Plan limits · remaining
      </header>
      {!usage.providers.length && <p>No plan limits reported yet.</p>}
      <div className="overflow-x-auto">
        <div
          className="grid items-center gap-x-4 gap-y-3"
          style={{ gridTemplateColumns: 'max-content ' + columns.map(() => 'minmax(5rem, 1fr)').join(' ') }}
        >
          {columns.length > 0 && (
            <>
              <span />
              {columns.map((c) => (
                <span key={c}>{c}</span>
              ))}
            </>
          )}
          {usage.providers.map(({ provider, windows, unavailable }) => (
            <div key={provider.name} className="contents">
              <span className="flex items-center gap-2 text-row text-foreground">
                <ProviderMark provider={provider} className={provider.mark && series[provider.mark]} />
                {provider.name}
              </span>
              {columns.map((c) => {
                const w = windows.find((entry) => entry.label === c)
                if (!w) return <span key={c}>—</span>
                const amount = percent(w.left)
                const critical = w.lowest <= CRITICAL_LEFT
                const stale = w.meters.some((m) => m.stale)
                return (
                  <span
                    key={c}
                    className={cn('flex items-center gap-2 tabular-nums', critical && 'text-destructive')}
                    title={w.meters
                      .map((m) =>
                        [m.label, percent(m.left) + '%', m.resetLabel, m.stale && 'last known']
                          .filter(Boolean)
                          .join(' · ')
                      )
                      .join('\n')}
                  >
                    <span className="h-1.5 flex-1 rounded-full bg-foreground/10">
                      <span
                        className={cn(
                          'block h-full rounded-full',
                          critical ? 'bg-destructive' : 'bg-foreground/55',
                          stale && 'opacity-50'
                        )}
                        style={{ width: amount + '%' }}
                      />
                    </span>
                    {amount}%{stale && <span className="sr-only"> last known</span>}
                  </span>
                )
              })}
              {unavailable && <span className="col-span-full">{unavailable}</span>}
            </div>
          ))}
        </div>
      </div>
      {usageError && (
        <p role="alert">
          {usageError}{' '}
          <Button variant="ghost" size="xs" onClick={retry}>
            Retry
          </Button>
        </p>
      )}
      {!history && !usageError && <p>Reading usage…</p>}
      {history && (
        <>
          <div className="flex flex-wrap items-end gap-4 pt-2">
            {(['cost', 'tokens'] as const).map((m) => (
              <Button
                key={m}
                variant="ghost"
                size="sm"
                className="h-auto flex-col items-start gap-0 px-1 py-1 text-xs"
                aria-pressed={m === metric}
                onClick={() => setMetric(m)}
              >
                <span className="text-title tabular-nums">
                  {m === 'cost'
                    ? unpriced
                      ? unpricedLabel
                      : formatUsd(history.costUsd)
                    : formatTokens(history.tokens.total)}
                </span>
                {m === 'cost' ? 'API estimate' : 'tokens'}
              </Button>
            ))}
            <span className="ml-auto">Last 7 days</span>
          </div>
          {Boolean(history.sources.length || history.unpricedTokens) && (
            <p>Partial history or missing prices. See Settings → Usage.</p>
          )}
          <div
            className="flex min-h-20 max-h-56 flex-1 items-stretch gap-2"
            aria-label={metric === 'cost' ? 'Daily API estimates' : 'Daily tokens'}
          >
            {history.buckets.map((bucket, i) => {
              const value = values[i] ?? 0
              const amount =
                metric === 'cost' &&
                bucket.tokens > 0 &&
                !bucket.tokensByProvider.some(
                  (tokens, index) => tokens > 0 && bucket.costByProvider[index] !== undefined
                )
                  ? unpricedLabel
                  : formatMetric(metric, value)
              const label = bucketLabel(bucket.startMs, history.bucketSize)
              const today = new Date(bucket.startMs).toDateString() === new Date().toDateString()
              const shares = history.providers.flatMap(({ provider }, index) => {
                if (!bucket.tokensByProvider[index]) return []
                const part = metric === 'cost' ? bucket.costByProvider[index] : bucket.tokensByProvider[index]
                return [{ provider, part }]
              })
              const details = [
                label + ' · ' + amount,
                ...shares.map(
                  ({ provider, part }) =>
                    provider.name + ' · ' + (part === undefined ? unpricedLabel : formatMetric(metric, part))
                )
              ].join('\n')
              return (
                <Tooltip key={bucket.startMs}>
                  <TooltipTrigger asChild>
                    <div
                      role="img"
                      tabIndex={0}
                      aria-label={details}
                      className="flex min-w-0 flex-1 flex-col gap-1 rounded-xs text-center focus-ring-inset"
                    >
                      <span className="relative min-h-12 flex-1">
                        <span
                          className="absolute inset-x-0 bottom-0 flex flex-col-reverse overflow-hidden rounded-t-xs"
                          style={{ height: (max ? (100 * value) / max : 0) + '%' }}
                        >
                          {shares.map(({ provider, part }) =>
                            part ? (
                              <span
                                key={provider.name}
                                className={cn(
                                  'bg-current/80',
                                  provider.mark ? series[provider.mark] : 'text-muted-foreground'
                                )}
                                style={{ height: (100 * part) / value + '%' }}
                              />
                            ) : null
                          )}
                        </span>
                      </span>
                      <span className={cn(today && 'font-medium text-foreground')}>
                        {today ? 'Today' : new Date(bucket.startMs).getDate()}
                      </span>
                    </div>
                  </TooltipTrigger>
                  <TooltipContent className="whitespace-pre-line">{details}</TooltipContent>
                </Tooltip>
              )
            })}
          </div>
        </>
      )}
    </section>
  )
})
