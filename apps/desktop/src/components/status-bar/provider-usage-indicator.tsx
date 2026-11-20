import { ChartNoAxesColumn } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { StatusBarIcon } from './status-bar'
import type { UsageLimitView, UsageView } from './status-bar-view'

/** From here a limit reads as nearly spent, as the context ring does. */
const CRITICAL = 0.9

type ProviderUsageIndicatorProps = {
  usage: UsageView
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * A chart icon in the status bar; its popover lists each provider's usage limits. The tooltip
 * names the limit closest to running out.
 */
export function ProviderUsageIndicator({ usage, defaultOpen }: ProviderUsageIndicatorProps) {
  const closest = usage.providers
    .flatMap((entry) => entry.limits.map((limit) => ({ name: entry.provider.name, limit })))
    .sort((a, b) => b.limit.fraction - a.limit.fraction)[0]
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label="Usage"
          hint={closest ? `${closest.name} ${closest.limit.label.toLowerCase()} ${percent(closest.limit)}%` : undefined}
          className={cn(closest && closest.limit.fraction >= CRITICAL && 'text-destructive')}
        >
          <ChartNoAxesColumn />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="w-80 p-0 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <div className="flex items-baseline justify-between gap-3 px-3 pt-3 pb-1">
          <span className="font-medium text-muted-foreground">Usage</span>
          <span className="text-muted-foreground">{usage.updatedLabel}</span>
        </div>
        <ul className="flex flex-col gap-6 px-3 pt-3 pb-3">
          {usage.providers.map((entry) => (
            <li key={entry.provider.name} className="flex flex-col gap-3">
              <div className="flex items-center gap-2 text-foreground">
                <ProviderMark provider={entry.provider} />
                <span className="font-medium">{entry.provider.name}</span>
                {entry.plan ? <span className="ml-auto text-muted-foreground">{entry.plan}</span> : null}
              </div>
              {entry.unavailable ? <p className="text-muted-foreground">{entry.unavailable}</p> : null}
              {entry.limits.map((limit) => (
                <UsageLimit key={limit.label} limit={limit} />
              ))}
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  )
}

function UsageLimit({ limit }: { limit: UsageLimitView }) {
  const critical = limit.fraction >= CRITICAL
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-baseline justify-between gap-3">
        <span className="text-foreground">{limit.label}</span>
        <span className={cn('text-muted-foreground tabular-nums', critical && 'text-destructive')}>
          {percent(limit)}%
        </span>
      </div>
      <div className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div
          className={cn('h-full rounded-full bg-foreground', critical && 'bg-destructive')}
          style={{ width: `${percent(limit)}%` }}
        />
      </div>
      <span className="text-muted-foreground tabular-nums">{limit.resetLabel}</span>
    </div>
  )
}

const percent = (limit: UsageLimitView) => Math.round(Math.min(Math.max(limit.fraction, 0), 1) * 100)

const stayOpen = (event: Event) => event.preventDefault()
