import { ArrowRotateCwIcon } from '@/components/ui/icons'
import { useEffect, useReducer } from 'react'
import { MAX_TIMER_DELAY_MS } from '@/lib/clock'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { cn } from '@/lib/class-names'
import type { ProviderUsageView, UsageMeterView, UsageView, UsageWindowView } from './usage-limits-view'
import { awaitingRefreshLabel, noProviderLimitsLabel, percent, refillsInLabel } from './usage-limits-wording'

/** At or under this share left a limit reads as nearly spent, as the context ring does. */
export const CRITICAL_LEFT = 0.1

/**
 * Each provider's plan limits as T3 Code's Limits view shows them: a card per window with what is
 * left, and a meter per account or model with its refill time. The status bar's popover stacks
 * them; the Settings Usage page sets them in two columns when there is room (GEN-113, GEN-210).
 */
export function UsageLimitProviders({ usage, columns = false }: { usage: UsageView; columns?: boolean }) {
  if (usage.providers.length === 0) return <p className="text-muted-foreground">{noProviderLimitsLabel}</p>
  return (
    <div className={cn('grid gap-6', columns && '@xl:grid-cols-2')}>
      {usage.providers.map((entry) => (
        <UsageLimitProvider key={entry.provider.name} entry={entry} />
      ))}
    </div>
  )
}

function UsageLimitProvider({ entry }: { entry: ProviderUsageView }) {
  return (
    <section aria-label={entry.provider.name} className="flex min-w-0 flex-col gap-2">
      <h3 className="flex items-center gap-2 text-sm font-medium text-foreground">
        <ProviderMark provider={entry.provider} />
        {entry.provider.name}
        {entry.plan ? <span className="ml-auto text-xs font-normal text-muted-foreground">{entry.plan}</span> : null}
      </h3>
      {entry.unavailable ? <p className="text-muted-foreground">{entry.unavailable}</p> : null}
      {entry.windows.map((window) => (
        <UsageLimitWindow key={window.label} window={window} />
      ))}
    </section>
  )
}

function UsageLimitWindow({ window }: { window: UsageWindowView }) {
  const critical = window.lowest <= CRITICAL_LEFT
  return (
    <div className="flex flex-col gap-3 rounded-lg bg-inset p-3">
      <div className="flex items-baseline gap-1.5">
        <span className="text-muted-foreground">{window.label}</span>
        <span
          className={cn('ml-auto text-title leading-none font-medium tabular-nums', critical && 'text-destructive')}
        >
          {percent(window.left)}%
        </span>
        <span className="text-muted-foreground">left</span>
      </div>
      <div className={cn('grid gap-x-4 gap-y-3', window.meters.length > 1 && 'grid-cols-2')}>
        {window.meters.map((meter, index) => (
          <UsageLimitMeter key={meter.id ?? index} meter={meter} />
        ))}
      </div>
    </div>
  )
}

function UsageLimitMeter({ meter }: { meter: UsageMeterView }) {
  const critical = meter.left <= CRITICAL_LEFT
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <div className="flex items-baseline gap-1.5 tabular-nums">
        {meter.label ? (
          <span title={meter.label} className="min-w-0 truncate text-foreground">
            {meter.label}
          </span>
        ) : null}
        <span className={cn('shrink-0 text-muted-foreground', critical && 'text-destructive')}>
          {percent(meter.left)}%
        </span>
        {meter.resetLabel ? (
          <span className="ml-auto flex shrink-0 items-center gap-1 text-muted-foreground">
            <ArrowRotateCwIcon aria-hidden="true" className="size-3" />
            <span className="sr-only">{refillsInLabel}</span>
            {meter.resetLabel}
          </span>
        ) : meter.awaitingRefresh ? (
          <span className="ml-auto shrink-0 text-muted-foreground">{awaitingRefreshLabel}</span>
        ) : null}
      </div>
      <div className="relative">
        {/* What is left fills from the start; the hatched rest is spent. */}
        <div className="usage-meter h-1.5 overflow-hidden rounded-full text-muted-foreground">
          <div
            className={cn('h-full rounded-full bg-muted-foreground', critical && 'bg-destructive')}
            style={{ width: `${percent(meter.left)}%` }}
          />
        </div>
        {meter.elapsed !== undefined ? (
          <div
            aria-hidden="true"
            className="absolute -top-0.5 h-2.5 w-0.5 -translate-x-1/2 rounded-full bg-foreground"
            style={{ left: `${percent(meter.elapsed)}%` }}
          />
        ) : null}
      </div>
    </div>
  )
}

/** Countdown labels change each minute. A reset can fall sooner, even on a full meter.
 * The closed icon needs only resets. Static fixtures and hidden cards need no clock. */
export function useUsageLimits(source: UsageView | ((nowMs: number) => UsageView), cardsVisible: boolean) {
  const [revision, tick] = useReducer((n: number) => n + 1, 0)
  const live = typeof source === 'function'
  const usage = live ? source(Date.now()) : source
  const nextReset = usage.nextResetAtMs
  useEffect(() => {
    if (!live || (!cardsVisible && nextReset === undefined)) return
    const untilReset = nextReset === undefined ? MAX_TIMER_DELAY_MS : nextReset - Date.now()
    const timer = setTimeout(tick, Math.min(untilReset, cardsVisible ? 60_000 : MAX_TIMER_DELAY_MS))
    return () => clearTimeout(timer)
  }, [live, cardsVisible, nextReset, revision])
  return usage
}
