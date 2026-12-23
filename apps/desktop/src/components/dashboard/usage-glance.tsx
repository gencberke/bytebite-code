// GEN-356 · pending: plan limits and the week's spend, visible without opening anything.
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { CRITICAL_LEFT } from '@/components/usage/usage-limit-cards'
import { percent } from '@/components/usage/usage-limits-wording'
import type { UsageView } from '@/components/usage/usage-limits-view'
import type { UsageHistoryView } from '@/components/usage/usage-page-view'
import { bucketLabel, formatUsd } from '@/components/usage/usage-wording'
import { cn } from '@/lib/class-names'
import { DashboardUsage } from './dashboard-usage'

type Props = { usage: UsageView; history: UsageHistoryView; strip?: boolean; className?: string }

/** Each provider's tightest limit: the one that stops work first. The whole glance opens the full Usage panel. */
export function UsageGlance({ usage, history, strip = false, className }: Props) {
  const max = Math.max(...history.buckets.map((bucket) => bucket.costUsd), 0)
  const limits = usage.providers.flatMap(({ provider, windows }) => {
    const tightest = [...windows].sort((a, b) => a.lowest - b.lowest)[0]
    return tightest ? [{ provider, label: tightest.label, left: tightest.lowest }] : []
  })
  const meter = (left: number) => (
    <span className={cn('h-1.5 rounded-full bg-foreground/10', strip ? 'w-6' : 'flex-1')}>
      <span
        className={cn('block h-full rounded-full', left <= CRITICAL_LEFT ? 'bg-destructive' : 'bg-foreground/55')}
        style={{ width: percent(left) + '%' }}
      />
    </span>
  )
  return (
    <Popover>
      <PopoverTrigger asChild>
        <RowButton
          aria-label="Usage, open details"
          className={cn(
            'text-xs text-muted-foreground',
            strip ? 'w-auto shrink-0 gap-3 rounded-md px-2 py-1' : 'flex-col items-stretch gap-3',
            className
          )}
        >
          {!strip && (
            <span className="flex items-baseline justify-between gap-2">
              <span className="text-label text-foreground">Usage</span>
              Tightest limit · left
            </span>
          )}
          <span className={strip ? 'flex items-center gap-3' : 'flex flex-col gap-2'}>
            {limits.map(({ provider, label, left }) => (
              <span
                key={provider.name}
                title={`${provider.name} · ${label} · ${percent(left)}% left`}
                className={cn('flex items-center', strip ? 'gap-1.5' : 'gap-2')}
              >
                <ProviderMark provider={{ ...provider, branded: true }} />
                {!strip && <span className="w-20 truncate text-row text-foreground">{provider.name}</span>}
                {meter(left)}
                <span className={cn('text-right text-foreground tabular-nums', !strip && 'w-8')}>{percent(left)}%</span>
                {!strip && <span className="w-12">{label}</span>}
              </span>
            ))}
          </span>
          {strip ? (
            <span className="tabular-nums">
              <span className="text-foreground">{formatUsd(history.costUsd)}</span> · 7 days
            </span>
          ) : (
            <span className="flex items-end gap-3">
              <span className="flex flex-col">
                <span className="text-title text-foreground tabular-nums">{formatUsd(history.costUsd)}</span>
                API estimate · 7 days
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
          )}
        </RowButton>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-96 p-0">
        <DashboardUsage usage={usage} history={history} retry={() => {}} />
      </PopoverContent>
    </Popover>
  )
}
