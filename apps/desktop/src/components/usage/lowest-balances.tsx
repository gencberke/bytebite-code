import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ChevronRightMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { ProviderUsageView, UsageView } from './usage-limits-view'
import { allModelsLabel, awaitingRefreshLabel, noProviderLimitsLabel, percent } from './usage-limits-wording'

export function LowestBalances({ usage }: { usage: UsageView }) {
  if (!usage.providers.length) return <p className="px-3 pb-3 text-muted-foreground">{noProviderLimitsLabel}</p>
  return (
    <div className="mx-1 [&>section]:border-t">
      {usage.providers.map((entry) => (
        <LowestBalance key={entry.provider.name} entry={entry} />
      ))}
    </div>
  )
}

function Provider({ entry }: { entry: ProviderUsageView }) {
  return (
    <span className="flex min-w-0 items-center gap-2 text-row font-medium">
      <span aria-hidden="true">
        <ProviderMark provider={entry.provider} />
      </span>
      {entry.provider.name}
      <span data-slot="usage-plan" className="truncate text-xs font-normal text-muted-foreground" title={entry.plan}>
        {entry.plan}
      </span>
    </span>
  )
}

function BalanceBar({ left }: { left: number }) {
  return (
    <span aria-hidden="true" className="block h-1.5 w-full overflow-hidden rounded-full bg-foreground/10">
      <span className="block h-full rounded-full bg-foreground/75" style={{ width: `${percent(left)}%` }} />
    </span>
  )
}

function LowestBalance({ entry }: { entry: ProviderUsageView }) {
  const [open, setOpen] = useState(false)
  const limit = entry.windows
    .flatMap((window) => window.meters.map((meter) => ({ window, meter })))
    .sort((a, b) => a.meter.left - b.meter.left)[0]
  if (!limit)
    return (
      <section aria-label={entry.provider.name} className="flex flex-col gap-1 px-3 py-3">
        <Provider entry={entry} />
        <p className="text-muted-foreground">{entry.unavailable ?? noProviderLimitsLabel}</p>
      </section>
    )
  const { window, meter } = limit
  return (
    <section aria-label={entry.provider.name} className="py-1">
      <RowButton aria-expanded={open} onClick={() => setOpen(!open)} className="flex-col items-stretch gap-2 px-3 py-3">
        <span className="flex items-center gap-2">
          <Provider entry={entry} />
          <span className="ml-auto shrink-0 text-row font-medium tabular-nums">{percent(meter.left)}% left</span>
          <ChevronRightMdIcon aria-hidden="true" className={cn('size-4 text-muted-foreground', open && 'rotate-90')} />
        </span>
        {!open && (
          <>
            <BalanceBar left={meter.left} />
            <span className="flex justify-between gap-2 text-muted-foreground">
              <span className="min-w-0 truncate">{[window.label, meter.label].filter(Boolean).join(' · ')}</span>
              {meter.resetLabel ? (
                <span className="shrink-0">Refills in {meter.resetLabel}</span>
              ) : meter.awaitingRefresh ? (
                <span className="shrink-0">{awaitingRefreshLabel}</span>
              ) : null}
            </span>
          </>
        )}
      </RowButton>
      {entry.unavailable && <p className="px-3 pb-2 text-muted-foreground">{entry.unavailable}</p>}
      {open && (
        <div className="flex flex-col gap-4 px-3 pb-3">
          {entry.windows.map((w) => (
            <section key={w.label} aria-label={w.label} className="flex flex-col gap-2">
              <h3 className="flex justify-between font-medium">
                {w.label}
                {w.meters.some((m) => m.resetLabel) && (
                  <span className="font-normal text-muted-foreground">Refills in</span>
                )}
              </h3>
              {w.meters.map((m, index) => (
                <div key={m.id ?? index} className="flex items-center gap-3 tabular-nums">
                  <span title={m.label} className="w-16 shrink-0 truncate">
                    {m.label ?? allModelsLabel}
                  </span>
                  <BalanceBar left={m.left} />
                  <span className="w-8 shrink-0 text-right font-medium">
                    {percent(m.left)}%<span className="sr-only"> left</span>
                  </span>
                  <span
                    className="w-14 shrink-0 text-right text-muted-foreground"
                    title={!m.resetLabel && m.awaitingRefresh ? awaitingRefreshLabel : undefined}
                  >
                    {m.resetLabel ?? (
                      <>
                        <span aria-hidden="true">—</span>
                        {m.awaitingRefresh && <span className="sr-only">{awaitingRefreshLabel}</span>}
                      </>
                    )}
                  </span>
                </div>
              ))}
            </section>
          ))}
        </div>
      )}
    </section>
  )
}
