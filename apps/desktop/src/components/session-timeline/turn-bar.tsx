import { ChevronRight } from 'lucide-react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { TurnBarView } from './timeline-view'

const statusText: Record<TurnBarView['status'], readonly [label: string, beforeDuration: string]> = {
  working: ['Working', 'for'],
  stopping: ['Stopping', 'after'],
  completed: ['Worked', 'for'],
  interrupted: ['Interrupted', 'after'],
  failed: ['Failed', 'after']
}

type TurnBarProps = {
  bar: TurnBarView
  /** Settled turns fold their work behind the bar. Omit both to render a static bar. */
  expanded?: boolean
  onToggle?: () => void
}

/**
 * The line under the user's message: how long the turn ran, then its model and tokens once
 * settled. After Capy it is centered between two hairlines, so it divides the user's message
 * from the turn's work.
 */
export function TurnBar({ bar, expanded, onToggle }: TurnBarProps) {
  const settled = bar.status !== 'working' && bar.status !== 'stopping'
  const [label, beforeDuration] = statusText[bar.status]
  const parts = [bar.durationLabel ? `${label} ${beforeDuration} ${bar.durationLabel}` : label]
  if (settled && bar.model) parts.push(bar.model)
  if (settled && bar.tokensLabel) parts.push(bar.tokensLabel)
  const text = parts.join(' · ')
  const className = cn(
    'flex min-h-control-md w-full items-center gap-3 text-sm text-chat-foreground-faint tabular-nums',
    bar.status === 'failed' && 'text-destructive'
  )
  const rule = <span aria-hidden="true" className="h-px min-w-6 flex-1 bg-border" />

  if (!onToggle || !settled) {
    return (
      <div data-slot="turn-bar" className={className}>
        {rule}
        <span className={cn('min-w-0 truncate', !settled && bar.durationLabel && 'text-breathe')}>{text}</span>
        {rule}
      </div>
    )
  }
  return (
    <RowButton
      // Only the text answers the pointer; the hairlines are the bar.
      variant="quiet"
      data-slot="turn-bar"
      aria-expanded={expanded ?? false}
      onClick={onToggle}
      className={cn(className, 'rounded-none hover:text-chat-foreground')}
    >
      {rule}
      <span className="flex min-w-0 items-center gap-1">
        <span className="min-w-0 truncate">{text}</span>
        <ChevronRight
          aria-hidden="true"
          className={cn(
            'size-3.5 shrink-0 transition-transform motion-reduce:transition-none',
            expanded && 'rotate-90'
          )}
        />
      </span>
      {rule}
    </RowButton>
  )
}
