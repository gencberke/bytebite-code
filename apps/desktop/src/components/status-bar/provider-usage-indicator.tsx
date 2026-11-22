import { ChartNoAxesColumn, RefreshCw } from 'lucide-react'
import { useRef } from 'react'
import { CRITICAL_LEFT as CRITICAL, percent, UsageLimitProviders, useMinuteClock } from '@/components/usage/usage-limit-cards'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { StatusBarIcon } from './status-bar'
import type { UsageView } from './status-bar-view'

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
        <div className="flex min-h-0 flex-col overflow-y-auto px-3 pt-1 pb-3">
          <UsageLimitProviders usage={usage} />
        </div>
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
