// Pending GEN-250 design (not approved): the Turn's line on the reply's left edge, after the
// owner's adoption of fullness proposal 2. The approved centered `TurnBar` and `SessionTurn` stay.
import { ChevronRight } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { turnLineText } from './pending-turn-wording'
import type { TurnBarView } from './timeline-view'

/**
 * "Worked for 22s · GPT-6.2 · 18k tokens" at the reply's left edge: the approved Turn bar's
 * words, size and height without its hairlines, so the answer leads. A live line breathes and
 * does not fold; a settled one is a disclosure whose text and chevron answer the pointer. A
 * failed Turn says so in the destructive step.
 */
export function TurnLine({
  bar,
  expanded = false,
  onToggle
}: {
  bar: TurnBarView
  expanded?: boolean
  onToggle?: () => void
}) {
  const live = bar.status === 'working' || bar.status === 'stopping'
  const parts = [bar.durationLabel ? `${turnLineText[bar.status]} ${bar.durationLabel}` : turnLineText[bar.status]]
  if (!live && bar.model) parts.push(bar.model)
  if (!live && bar.tokensLabel) parts.push(bar.tokensLabel)
  const text = parts.join(' · ')
  const className = cn(
    'flex min-h-control-md min-w-0 items-center gap-1 px-1 text-sm tabular-nums',
    bar.status === 'failed' ? 'text-destructive' : 'text-chat-foreground-faint'
  )

  if (live || !onToggle) {
    return (
      <div data-slot="turn-line" className={className}>
        <span className={cn('min-w-0 truncate', live && bar.durationLabel && 'text-breathe')}>{text}</span>
      </div>
    )
  }
  return (
    <RowButton
      // A line of the conversation: its text and chevron answer the pointer, with no wash.
      variant="quiet"
      data-slot="turn-line"
      aria-expanded={expanded}
      onClick={onToggle}
      className={cn(className, 'w-auto max-w-full self-start hover:text-chat-foreground')}
    >
      <span className="min-w-0 truncate">{text}</span>
      <ChevronRight
        aria-hidden="true"
        className={cn('size-3.5 shrink-0 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
      />
    </RowButton>
  )
}

type PendingTurnProps = {
  /** The user's message, or for a Turn the provider began, the line naming the task that ended. */
  user: ReactNode
  bar: TurnBarView
  /** Reasoning, tool runs and interim replies: folded behind the line once the Turn settles. */
  work: ReactNode
  /** Items that stay in view when the Turn folds: a running background task, a plan, a notice. */
  kept?: ReactNode
  /** The final reply, always in view. */
  answer?: ReactNode
  /** The Turn's changes as one line, under the reply. */
  changes?: ReactNode
  defaultExpanded?: boolean
}

/** One Turn with the left-aligned line, on the approved Turn's rhythm. */
export function PendingTurn({ user, bar, work, kept, answer, changes, defaultExpanded = false }: PendingTurnProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const live = bar.status === 'working' || bar.status === 'stopping'
  return (
    <section data-slot="session-turn" className="flex flex-col gap-3">
      {user}
      <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded(!expanded)} />
      {live || expanded ? (
        <div data-slot="turn-work" className="flex flex-col gap-1">
          {work}
        </div>
      ) : null}
      {kept}
      {answer}
      {changes}
    </section>
  )
}
