import { ArrowRotateCwIcon, BarChartIcon } from '@/components/ui/icons'
import { useEffect, useRef, useState } from 'react'
import { CRITICAL_LEFT as CRITICAL, useUsageLimits } from '@/components/usage/usage-limit-cards'
import { LowestBalances } from '@/components/usage/lowest-balances'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { closestLimit, refreshLimitsLabel } from '@/components/usage/usage-limits-wording'
import { StatusBarIcon } from './status-bar'
import type { UsageView } from './status-bar-view'

type ProviderUsageIndicatorProps = {
  /** The limits, or how to word them at a moment so refill times count down each minute. */
  usage: UsageView | ((nowMs: number) => UsageView)
  /** Asks the providers for their limits again. */
  onRefresh?: () => void
  /** Held while the popover is open, so the engine keeps the limits fresh meanwhile; returns the release. */
  onWatch?: () => () => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * A chart icon in the status bar; its popover shows each provider's plan limits compactly, with
 * the lowest remaining meter first (GEN-299), then the balance left, and a meter per account
 * or model with its refill time. The tooltip names the window closest to running out.
 */
export function ProviderUsageIndicator({
  usage: source,
  onRefresh,
  onWatch,
  defaultOpen
}: ProviderUsageIndicatorProps) {
  const content = useRef<HTMLDivElement>(null)
  // Opening asks for fresh limits once; reopening within a minute reuses the last read. While open,
  // the engine refreshes them every five minutes (usage-limits spec).
  const [open, setOpen] = useState(defaultOpen ?? false)
  const usage = useUsageLimits(source, open)
  useEffect(() => (open ? onWatch?.() : undefined), [open, onWatch])
  const askedAt = useRef(0)
  const openChange = (next: boolean) => {
    setOpen(next)
    if (!next || !onRefresh || Date.now() - askedAt.current < MINUTE) return
    askedAt.current = Date.now()
    onRefresh()
  }
  const closest = closestLimit(usage)
  return (
    <Popover open={open} onOpenChange={openChange}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label="Usage"
          hint={closest?.hint}
          className={cn(closest && closest.left <= CRITICAL && 'text-destructive')}
        >
          <BarChartIcon />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        aria-label="Usage limits"
        className="max-h-(--radix-popover-content-available-height) w-84 overflow-y-auto p-0 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        ref={content}
        tabIndex={-1}
        // Focus the popover itself: on Refresh, its tooltip would cover the first provider's plan.
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          content.current?.focus()
        }}
      >
        <div className="flex h-control-lg items-center gap-2 pr-1.5 pl-3">
          <span className="text-row font-medium">Lowest remaining</span>
          {usage.updatedLabel ? <span className="ml-auto text-muted-foreground">{usage.updatedLabel}</span> : null}
          {onRefresh ? (
            <IconButton
              label={refreshLimitsLabel}
              size="xs"
              side="right"
              onClick={onRefresh}
              className={usage.updatedLabel ? undefined : 'ml-auto'}
            >
              <ArrowRotateCwIcon />
            </IconButton>
          ) : null}
        </div>
        <LowestBalances usage={usage} />
      </PopoverContent>
    </Popover>
  )
}

const MINUTE = 60_000

const stayOpen = (event: Event) => event.preventDefault()
