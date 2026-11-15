import { ChevronRight } from 'lucide-react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { TurnBarView } from './timeline-view'

const statusText: Record<TurnBarView['status'], string> = {
  working: 'Working for',
  stopping: 'Stopping after',
  completed: 'Worked for',
  interrupted: 'Interrupted after',
  failed: 'Failed after'
}

type TurnBarProps = {
  bar: TurnBarView
  /** Settled turns fold their work behind the bar. Omit both to render a static bar. */
  expanded?: boolean
  onToggle?: () => void
}

/** The line under the user's message: how long the turn ran, then its model and tokens once settled. */
export function TurnBar({ bar, expanded, onToggle }: TurnBarProps) {
  const settled = bar.status !== 'working' && bar.status !== 'stopping'
  const parts = [`${statusText[bar.status]} ${bar.durationLabel}`]
  if (settled && bar.model) parts.push(bar.model)
  if (settled && bar.tokensLabel) parts.push(bar.tokensLabel)
  const text = parts.join(' · ')
  const className = cn(
    'flex min-h-control-md w-full items-center gap-1 border-b text-left text-sm text-chat-foreground-faint tabular-nums',
    bar.status === 'failed' && 'text-destructive'
  )

  if (!onToggle || !settled) {
    return (
      <div data-slot="turn-bar" className={className}>
        <span className={cn(!settled && 'text-shimmer')}>{text}</span>
      </div>
    )
  }
  return (
    <RowButton
      // The rule under it is the bar; only the text answers the pointer.
      variant="quiet"
      data-slot="turn-bar"
      aria-expanded={expanded ?? false}
      onClick={onToggle}
      className={cn(className, 'rounded-none hover:text-chat-foreground')}
    >
      {text}
      <ChevronRight
        aria-hidden="true"
        className={cn('size-3.5 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
      />
    </RowButton>
  )
}
