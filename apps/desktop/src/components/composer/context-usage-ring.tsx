import { CircleDashedIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import type { ContextUsageView } from './composer-view'

const CRITICAL = 0.9
const RADIUS = 6
const CIRCUMFERENCE = 2 * Math.PI * RADIUS

type ContextUsageRingProps = {
  usage: ContextUsageView
  showPercentage?: boolean
  /** Fixtures only: render open and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: boolean
}

/** How full the provider's context window is. Rendered only once the provider reports it. */
export function ContextUsageRing({ usage, showPercentage = false, defaultOpen }: ContextUsageRingProps) {
  const fraction = usage.fraction === undefined ? undefined : Math.min(Math.max(usage.fraction, 0), 1)
  const critical = fraction !== undefined && fraction >= CRITICAL
  const percent = fraction === undefined ? undefined : Math.round(fraction * 100)

  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <IconButton
          size="xs"
          side="top"
          label={percent === undefined ? 'Context usage' : `Context ${percent}% used`}
          className={cn(
            showPercentage && percent !== undefined && 'w-auto px-2 tabular-nums',
            critical && 'text-destructive'
          )}
        >
          {fraction === undefined ? (
            <CircleDashedIcon className="size-4" aria-hidden="true" />
          ) : (
            <ContextRingMark fraction={fraction} />
          )}
          {showPercentage && percent !== undefined ? <span aria-hidden="true">{percent}%</span> : null}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="flex w-72 flex-col gap-2 p-3 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <div className="flex items-baseline justify-between">
          <span className="font-medium text-foreground">Context</span>
          {percent === undefined ? null : (
            <span className={cn('tabular-nums text-muted-foreground', critical && 'text-destructive')}>{percent}%</span>
          )}
        </div>
        {percent === undefined ? null : (
          <div className="h-1.5 overflow-hidden rounded-full bg-muted">
            <div
              className={cn('h-full rounded-full bg-foreground', critical && 'bg-destructive')}
              style={{ width: `${percent}%` }}
            />
          </div>
        )}
        <p className="tabular-nums text-muted-foreground">
          {usage.windowLabel
            ? `${usage.usedLabel} of ${usage.windowLabel} tokens`
            : `${usage.usedLabel} tokens reported. Context window size not reported.`}
          {usage.estimated ? ' (estimated)' : ''}
        </p>
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()

/** The ring itself: how full the window is, in the text color around it. */
export function ContextRingMark({ fraction, className }: { fraction: number; className?: string }) {
  return (
    <svg viewBox="0 0 16 16" className={cn('size-4 -rotate-90', className)} aria-hidden="true">
      {/* The track is the ring's own color at a quarter strength, in SVG rather than as an opacity step. */}
      <circle cx="8" cy="8" r={RADIUS} fill="none" strokeWidth="2" strokeOpacity={0.25} className="stroke-current" />
      <circle
        cx="8"
        cy="8"
        r={RADIUS}
        fill="none"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={CIRCUMFERENCE}
        strokeDashoffset={CIRCUMFERENCE * (1 - fraction)}
        className="stroke-current"
      />
    </svg>
  )
}
