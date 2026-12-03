import { ArrowRotateCwIcon, BarChartIcon } from '@/components/ui/icons'
import { useEffect, useReducer, useRef, useState } from 'react'
import { CRITICAL_LEFT as CRITICAL, percent, UsageLimitProviders } from '@/components/usage/usage-limit-cards'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { StatusBarIcon, useStatusMenuPlacement } from './status-bar'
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
 * A chart icon in the status bar; its popover shows each provider's plan limits compactly, after
 * T3 Code's Limits view (GEN-113): a card per window with what is left, and a meter per account
 * or model with its refill time. The tooltip names the window closest to running out.
 */
export function ProviderUsageIndicator({
  usage: source,
  onRefresh,
  onWatch,
  defaultOpen
}: ProviderUsageIndicatorProps) {
  const content = useRef<HTMLDivElement>(null)
  const menu = useStatusMenuPlacement('end')
  // Opening asks for fresh limits once; reopening within a minute reuses the last read. While open,
  // the engine refreshes them every five minutes (usage-limits spec).
  const [open, setOpen] = useState(defaultOpen ?? false)
  const [clockRevision, updateUsageTime] = useReducer((revision: number) => revision + 1, 0)
  const timeDependent = typeof source === 'function'
  const usage = timeDependent ? source(Date.now()) : source
  const nextResetAtMs = usage.nextResetAtMs
  useEffect(() => {
    if (!timeDependent) return
    if (open) {
      const timer = setTimeout(updateUsageTime, MINUTE)
      return () => clearTimeout(timer)
    }
    if (nextResetAtMs === undefined) return
    // The closed icon shows a quota percentage, which only changes on a read or a reset.
    const timer = setTimeout(updateUsageTime, Math.min(nextResetAtMs - Date.now(), MAX_TIMEOUT_MS))
    return () => clearTimeout(timer)
  }, [open, timeDependent, nextResetAtMs, clockRevision])
  useEffect(() => (open ? onWatch?.() : undefined), [open, onWatch])
  const askedAt = useRef(0)
  const openChange = (next: boolean) => {
    setOpen(next)
    if (!next || !onRefresh || Date.now() - askedAt.current < MINUTE) return
    askedAt.current = Date.now()
    onRefresh()
  }
  const closest = usage.providers
    .flatMap((entry) => entry.windows.map((window) => ({ name: entry.provider.name, window })))
    .sort((a, b) => a.window.lowest - b.window.lowest)[0]
  return (
    <Popover open={open} onOpenChange={openChange}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label="Usage"
          hint={
            closest
              ? `${closest.name} ${closest.window.label.toLowerCase()} ${percent(closest.window.lowest)}% left`
              : undefined
          }
          className={cn(closest && closest.window.lowest <= CRITICAL && 'text-destructive')}
        >
          <BarChartIcon />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        {...menu}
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
              <ArrowRotateCwIcon />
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

const MINUTE = 60_000
const MAX_TIMEOUT_MS = 2_147_483_647

const stayOpen = (event: Event) => event.preventDefault()
