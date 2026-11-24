// Pending GEN-250 design (not approved): the Turn's line on the reply's left edge, after the
// owner's adoption of fullness proposal 2. The approved centered `TurnBar` and `SessionTurn` stay.
import { ChevronRight } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { turnLineText } from './pending-turn-wording'
import type { TurnBarView } from './timeline-view'

/** Model and tokens beside the duration, a step quieter: "GPT-6.2 · 182k tokens". */
function TurnLineMeta({ bar }: { bar: TurnBarView }) {
  const parts = [bar.model, bar.tokensLabel].filter(Boolean)
  if (!parts.length) return null
  return <span className="min-w-0 truncate text-xs text-chat-foreground-faint">{parts.join(' · ')}</span>
}

/**
 * "Worked for 22s" at the reply's left edge, with no hairlines, so the answer leads. A live Turn's
 * line breathes and does not fold (its work is in view); a settled one is a disclosure for its
 * work, with its model and tokens beside it. A failed Turn says so in the destructive color.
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
  const text = bar.durationLabel ? `${turnLineText[bar.status]} ${bar.durationLabel}` : turnLineText[bar.status]
  const tone = cn('text-sm tabular-nums', bar.status === 'failed' ? 'text-destructive' : 'text-chat-foreground-faint')

  if (live || !onToggle) {
    return (
      <div data-slot="turn-line" className={cn('flex min-h-control-sm min-w-0 items-center gap-2 px-1', tone)}>
        <span className={cn('shrink-0', live && 'text-breathe')}>{text}</span>
        {live ? null : <TurnLineMeta bar={bar} />}
      </div>
    )
  }
  return (
    <div data-slot="turn-line" className="flex min-h-control-sm min-w-0 items-center gap-2">
      <RowButton
        // A line of the conversation: its text and chevron answer the pointer, with no wash.
        variant="quiet"
        aria-expanded={expanded}
        onClick={onToggle}
        className={cn('group/turn-line w-auto shrink-0 gap-1 px-1 hover:text-chat-foreground', tone)}
      >
        <span>{text}</span>
        <ChevronRight
          aria-hidden="true"
          className={cn(
            'size-3.5 shrink-0 transition-transform motion-reduce:transition-none',
            expanded && 'rotate-90'
          )}
        />
      </RowButton>
      <TurnLineMeta bar={bar} />
    </div>
  )
}

type PendingTurnProps = {
  /** The user's message. A provider-origin Turn has none: its first row names the task that ended. */
  user?: ReactNode
  /** In place of the user's message: the notice naming the task that ended. */
  origin?: ReactNode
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

/**
 * One Turn with the left-aligned line. The user's message stands apart; the line, the work, the
 * reply and the changes line read as one block.
 */
export function PendingTurn({
  user,
  origin,
  bar,
  work,
  kept,
  answer,
  changes,
  defaultExpanded = false
}: PendingTurnProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const live = bar.status === 'working' || bar.status === 'stopping'
  return (
    <section data-slot="session-turn" className="flex flex-col gap-6">
      {/* A provider-origin Turn's notice stands where the user's message would. */}
      {user ?? origin}
      <div className="flex flex-col gap-3">
        <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded(!expanded)} />
        {live || expanded ? (
          <div data-slot="turn-work" className="flex flex-col gap-1">
            {work}
          </div>
        ) : null}
        {kept}
        {answer}
        {changes}
      </div>
    </section>
  )
}
