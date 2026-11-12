import { ChevronRight } from 'lucide-react'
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
    'flex min-h-8 w-full items-center gap-1 border-b text-left text-sm text-chat-foreground-faint tabular-nums',
    bar.status === 'failed' && 'text-destructive'
  )

  if (!onToggle || !settled) {
    return (
      <div data-slot="turn-bar" className={className}>
        {text}
      </div>
    )
  }
  return (
    <button
      type="button"
      data-slot="turn-bar"
      aria-expanded={expanded ?? false}
      onClick={onToggle}
      className={cn(
        className,
        'hover:text-chat-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none focus-visible:ring-inset'
      )}
    >
      {text}
      <ChevronRight
        aria-hidden="true"
        className={cn('size-3.5 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
      />
    </button>
  )
}
