import { memo } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { ChevronDownMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { CRITICAL_LEFT, useUsageLimits } from '@/components/usage/usage-limit-cards'
import { allModelsLabel, awaitingRefreshLabel, percent } from '@/components/usage/usage-limits-wording'
import { apiEstimateLabel, bucketLabel, formatUsd, unpricedLabel } from '@/components/usage/usage-wording'
import { cn } from '@/lib/class-names'
import { DashboardUsage } from './dashboard-usage'
import type { DashboardActions, DashboardView } from './dashboard-view'

/**
 * Each provider's tightest limit: the one that stops work first. The heading folds the panel to the
 * tightest of them all, so a low limit still shows; the readings open the full Usage panel. In a narrow
 * Dashboard the readings pair up without their bars, and the week's estimate stays in the full panel.
 */
export const UsageGlance = memo(function UsageGlance({
  usage: source,
  history,
  usageError,
  folded,
  retry,
  onFold
}: Pick<DashboardView, 'usage' | 'history' | 'usageError'> & {
  folded: boolean
  retry: DashboardActions['retryUsage']
  onFold: DashboardActions['foldUsage']
}) {
  const usage = useUsageLimits(source, true)
  const empty = history && history.sessions === 0 && history.tokens.total === 0
  const unpriced = history && history.tokens.total > 0 && history.tokens.total === history.unpricedTokens
  const max = Math.max(...(history?.buckets.map((bucket) => bucket.costUsd) ?? []), 0)
  const limits = usage.providers.flatMap(({ provider, windows }) => {
    const tightest = [...windows].sort((a, b) => a.lowest - b.lowest)[0]
    if (!tightest) return []
    const meter = tightest.meters.find((m) => m.left === tightest.lowest) ?? tightest.meters[0]
    const scope = meter?.label && meter.label !== allModelsLabel ? meter.label : undefined
    const label = scope ? `${scope} · ${tightest.label}` : tightest.label
    return [
      {
        provider,
        label,
        left: tightest.lowest,
        stale: Boolean(meter?.stale ?? tightest.meters.some((m) => m.stale)),
        awaitingRefresh: Boolean(meter?.awaitingRefresh)
      }
    ]
  })
  const closest = [...limits].sort((a, b) => a.left - b.left)[0]
  return (
    <section aria-label="Usage" className="flex flex-col gap-3 text-xs text-muted-foreground">
      <RowButton aria-expanded={!folded} className="gap-2" onClick={() => onFold(!folded)}>
        <span className="flex-1 text-label text-foreground">Usage</span>
        {!folded ? (
          'Tightest limit · left'
        ) : closest ? (
          <span className="flex items-center gap-1.5">
            <ProviderMark provider={closest.provider} />
            <span
              className={cn('tabular-nums', closest.left <= CRITICAL_LEFT ? 'text-destructive' : 'text-foreground')}
            >
              {percent(closest.left)}% left
            </span>
          </span>
        ) : null}
        <ChevronDownMdIcon className={cn('size-4', !folded && 'rotate-180')} />
      </RowButton>
      {!folded && (
        <Popover>
          <PopoverTrigger asChild>
            <RowButton aria-label="Usage details" className="flex-col items-stretch gap-3">
              <span className="grid grid-cols-2 gap-x-6 gap-y-2 @3xl:grid-cols-1">
                {!limits.length && <span className="col-span-full">No plan limits reported yet.</span>}
                {limits.map(({ provider, label, left, stale, awaitingRefresh }) => (
                  <span key={provider.name} className="flex min-w-0 items-center gap-2">
                    <ProviderMark provider={provider} />
                    <span className="min-w-0 flex-1 truncate text-row @3xl:w-20 @3xl:flex-none text-foreground">
                      {provider.name}
                    </span>
                    <span className="hidden h-1.5 flex-1 rounded-full bg-foreground/10 @3xl:block">
                      <span
                        className={cn(
                          'block h-full rounded-full',
                          left <= CRITICAL_LEFT ? 'bg-destructive' : 'bg-foreground/55',
                          stale && 'opacity-50'
                        )}
                        style={{ width: percent(left) + '%' }}
                      />
                    </span>
                    <span className="w-8 text-right text-foreground tabular-nums">
                      {percent(left)}%{stale && <span className="sr-only"> last known</span>}
                      {!stale && awaitingRefresh && <span className="sr-only"> {awaitingRefreshLabel}</span>}
                    </span>
                    <span className="w-2/5 max-w-28 shrink-0 truncate text-right @3xl:w-28" title={label}>
                      {label}
                    </span>
                  </span>
                ))}
              </span>
              {history ? (
                <span className="hidden items-end gap-3 @3xl:flex">
                  <span className="flex flex-col">
                    <span className="text-title text-foreground tabular-nums">
                      {empty ? '—' : unpriced ? unpricedLabel : formatUsd(history.costUsd)}
                    </span>
                    {apiEstimateLabel(Boolean(history.sources.length || history.unpricedTokens))} · 7 days
                  </span>
                  <span aria-hidden className="ml-auto flex h-control-sm w-28 items-end gap-0.5">
                    {history.buckets.map((bucket, index) => (
                      <span
                        key={bucket.startMs}
                        title={`${bucketLabel(bucket.startMs, history.bucketSize)} · ${formatUsd(bucket.costUsd)}`}
                        className={cn(
                          'min-h-0.5 flex-1 rounded-t-xs',
                          index === history.buckets.length - 1 ? 'bg-foreground/80' : 'bg-foreground/30'
                        )}
                        style={{ height: (max ? (100 * bucket.costUsd) / max : 0) + '%' }}
                      />
                    ))}
                  </span>
                </span>
              ) : (
                <span>{usageError ?? 'Reading usage…'}</span>
              )}
            </RowButton>
          </PopoverTrigger>
          <PopoverContent align="end" className="w-96 p-0">
            <DashboardUsage usage={source} history={history} usageError={usageError} retry={retry} />
          </PopoverContent>
        </Popover>
      )}
    </section>
  )
})
