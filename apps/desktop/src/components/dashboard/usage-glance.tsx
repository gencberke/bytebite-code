// GEN-356 · pending: plan limits and the week's spend, visible without opening anything.
import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { ChevronDownMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { CRITICAL_LEFT } from '@/components/usage/usage-limit-cards'
import { percent } from '@/components/usage/usage-limits-wording'
import type { UsageView } from '@/components/usage/usage-limits-view'
import type { UsageHistoryView } from '@/components/usage/usage-page-view'
import { bucketLabel, formatUsd } from '@/components/usage/usage-wording'
import { cn } from '@/lib/class-names'
import { DashboardUsage } from './dashboard-usage'

/**
 * Each provider's tightest limit: the one that stops work first. The heading folds the panel to the
 * tightest of them all, so a low limit still shows; the readings open the full Usage panel.
 */
export function UsageGlance({
  usage,
  history,
  defaultOpen = true
}: {
  usage: UsageView
  history: UsageHistoryView
  defaultOpen?: boolean
}) {
  const [open, setOpen] = useState(defaultOpen)
  const max = Math.max(...history.buckets.map((bucket) => bucket.costUsd), 0)
  const limits = usage.providers.flatMap(({ provider, windows }) => {
    const tightest = [...windows].sort((a, b) => a.lowest - b.lowest)[0]
    return tightest ? [{ provider, label: tightest.label, left: tightest.lowest }] : []
  })
  const closest = [...limits].sort((a, b) => a.left - b.left)[0]
  return (
    <section aria-label="Usage" className="flex flex-col gap-3 text-xs text-muted-foreground">
      <RowButton aria-expanded={open} className="gap-2" onClick={() => setOpen(!open)}>
        <span className="flex-1 text-label text-foreground">Usage</span>
        {open ? (
          'Tightest limit · left'
        ) : closest ? (
          <span className="flex items-center gap-1.5">
            <ProviderMark provider={{ ...closest.provider, branded: true }} />
            <span
              className={cn('tabular-nums', closest.left <= CRITICAL_LEFT ? 'text-destructive' : 'text-foreground')}
            >
              {percent(closest.left)}% left
            </span>
          </span>
        ) : null}
        <ChevronDownMdIcon className={cn('size-4', !open && 'rotate-180')} />
      </RowButton>
      {open && (
        <Popover>
          <PopoverTrigger asChild>
            <RowButton aria-label="Usage details" className="flex-col items-stretch gap-3">
              <span className="flex flex-col gap-2">
                {limits.map(({ provider, label, left }) => (
                  <span key={provider.name} className="flex items-center gap-2">
                    <ProviderMark provider={{ ...provider, branded: true }} />
                    <span className="w-20 truncate text-row text-foreground">{provider.name}</span>
                    <span className="h-1.5 flex-1 rounded-full bg-foreground/10">
                      <span
                        className={cn(
                          'block h-full rounded-full',
                          left <= CRITICAL_LEFT ? 'bg-destructive' : 'bg-foreground/55'
                        )}
                        style={{ width: percent(left) + '%' }}
                      />
                    </span>
                    <span className="w-8 text-right text-foreground tabular-nums">{percent(left)}%</span>
                    <span className="w-12">{label}</span>
                  </span>
                ))}
              </span>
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
            </RowButton>
          </PopoverTrigger>
          <PopoverContent align="end" className="w-96 p-0">
            <DashboardUsage usage={usage} history={history} retry={() => {}} />
          </PopoverContent>
        </Popover>
      )}
    </section>
  )
}
