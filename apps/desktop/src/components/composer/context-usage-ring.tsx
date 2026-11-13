import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import type { ContextUsageView } from './composer-view'

const CRITICAL = 0.9
const RADIUS = 6
const CIRCUMFERENCE = 2 * Math.PI * RADIUS

type ContextUsageRingProps = {
  usage: ContextUsageView
  /** Fixtures only: render open and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: boolean
}

/** How full the provider's context window is. Rendered only once the provider reports it. */
export function ContextUsageRing({ usage, defaultOpen }: ContextUsageRingProps) {
  const fraction = Math.min(Math.max(usage.fraction, 0), 1)
  const critical = fraction >= CRITICAL
  const percent = Math.round(fraction * 100)

  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          className={cn('size-7', critical && 'text-destructive')}
          aria-label={`Context ${percent}% used`}
        >
          <svg viewBox="0 0 16 16" className="size-4 -rotate-90" aria-hidden="true">
            <circle cx="8" cy="8" r={RADIUS} fill="none" strokeWidth="2" className="stroke-current opacity-25" />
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
        </Button>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="flex w-72 flex-col gap-2 p-3 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <div className="flex items-baseline justify-between">
          <span className="font-medium text-foreground">Context</span>
          <span className={cn('tabular-nums text-muted-foreground', critical && 'text-destructive')}>{percent}%</span>
        </div>
        <div className="h-1.5 overflow-hidden rounded-full bg-muted">
          <div
            className={cn('h-full rounded-full bg-foreground', critical && 'bg-destructive')}
            style={{ width: `${percent}%` }}
          />
        </div>
        <p className="tabular-nums text-muted-foreground">
          {usage.usedLabel} of {usage.windowLabel} tokens{usage.estimated ? ' (estimated)' : ''}
        </p>
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
