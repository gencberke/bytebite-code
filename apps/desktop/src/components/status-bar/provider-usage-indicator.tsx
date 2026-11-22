import { ChartNoAxesColumn, RefreshCw, RotateCw } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { StatusBarIcon } from './status-bar'
import type { UsageMeterView, UsageView, UsageWindowView } from './status-bar-view'

/** At or under this share left a limit reads as nearly spent, as the context ring does. */
const CRITICAL = 0.1

type ProviderUsageIndicatorProps = {
  /** The limits, or how to word them at a moment so refill times count down each minute. */
  usage: UsageView | ((nowMs: number) => UsageView)
  /** Asks the providers for their limits again. */
  onRefresh?: () => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * A chart icon in the status bar; its popover shows each provider's plan limits compactly, after
 * T3 Code's Limits view (GEN-113): a card per window with what is left, and a meter per account
 * or model with its refill time. The tooltip names the window closest to running out.
 */
export function ProviderUsageIndicator({ usage: source, onRefresh, defaultOpen }: ProviderUsageIndicatorProps) {
  const now = useMinuteClock()
  const usage = typeof source === 'function' ? source(now) : source
  const content = useRef<HTMLDivElement>(null)
  const closest = usage.providers
    .flatMap((entry) => entry.windows.map((window) => ({ name: entry.provider.name, window })))
    .sort((a, b) => a.window.left - b.window.left)[0]
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label="Usage"
          hint={
            closest ? `${closest.name} ${closest.window.label.toLowerCase()} ${percent(closest.window.left)}% left` : undefined
          }
          className={cn(closest && closest.window.left <= CRITICAL && 'text-destructive')}
        >
          <ChartNoAxesColumn />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="flex max-h-(--radix-popover-content-available-height) w-96 flex-col p-0 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        ref={content}
        tabIndex={-1}
        // Focus the popover itself: on Refresh, its tooltip would cover the first provider's plan.
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          content.current?.focus()
        }}
      >
        <div className="flex h-control-md shrink-0 items-center gap-2 pr-1.5 pl-3">
          <span className="font-medium text-foreground">Usage limits</span>
          {usage.updatedLabel ? <span className="text-muted-foreground">{usage.updatedLabel}</span> : null}
          {onRefresh ? (
            <IconButton label="Refresh usage limits" size="xs" onClick={onRefresh} className="ml-auto">
              <RefreshCw />
            </IconButton>
          ) : null}
        </div>
        <div className="flex min-h-0 flex-col gap-6 overflow-y-auto px-3 pt-1 pb-3">
          {usage.providers.length === 0 ? (
            <p className="text-muted-foreground">No provider has reported plan limits yet.</p>
          ) : null}
          {usage.providers.map((entry) => (
            <section key={entry.provider.name} aria-label={entry.provider.name} className="flex flex-col gap-2">
              <h3 className="flex items-center gap-2 text-sm font-medium text-foreground">
                <ProviderMark provider={entry.provider} />
                {entry.provider.name}
                {entry.plan ? <span className="ml-auto text-xs font-normal text-muted-foreground">{entry.plan}</span> : null}
              </h3>
              {entry.unavailable ? <p className="text-muted-foreground">{entry.unavailable}</p> : null}
              {entry.windows.map((window) => (
                <UsageWindow key={window.label} window={window} />
              ))}
            </section>
          ))}
        </div>
      </PopoverContent>
    </Popover>
  )
}

function UsageWindow({ window }: { window: UsageWindowView }) {
  const critical = window.left <= CRITICAL
  return (
    <div className="flex flex-col gap-3 rounded-lg bg-inset p-3">
      <div className="flex items-baseline gap-1.5">
        <span className="text-muted-foreground">{window.label}</span>
        <span className={cn('ml-auto text-title leading-none font-medium tabular-nums', critical && 'text-destructive')}>
          {percent(window.left)}%
        </span>
        <span className="text-muted-foreground">left</span>
      </div>
      <div className={cn('grid gap-x-4 gap-y-3', window.meters.length > 1 && 'grid-cols-2')}>
        {window.meters.map((meter, index) => (
          <UsageMeter key={meter.label ?? index} meter={meter} />
        ))}
      </div>
    </div>
  )
}

function UsageMeter({ meter }: { meter: UsageMeterView }) {
  const critical = meter.left <= CRITICAL
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <div className="flex items-baseline gap-1.5 tabular-nums">
        {meter.label ? <span className="min-w-0 truncate text-foreground">{meter.label}</span> : null}
        <span className={cn('shrink-0 text-muted-foreground', critical && 'text-destructive')}>{percent(meter.left)}%</span>
        {meter.resetLabel ? (
          <span className="ml-auto flex shrink-0 items-center gap-1 text-muted-foreground">
            <RotateCw aria-hidden="true" className="size-3" />
            <span className="sr-only">Refills in</span>
            {meter.resetLabel}
          </span>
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

const percent = (share: number) => Math.round(Math.min(Math.max(share, 0), 1) * 100)

const stayOpen = (event: Event) => event.preventDefault()

function useMinuteClock() {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000)
    return () => clearInterval(timer)
  }, [])
  return now
}
