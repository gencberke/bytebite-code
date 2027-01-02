import { Fragment } from 'react'
import { ActivityMark } from '@/components/ui/activity-mark'
import { ChevronRightMdIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { usePresentationTime } from '@/lib/presentation-clock'
import type { TurnBarView } from './timeline-view'
import { turnDurationLabel } from './turn-wording'

/** The line's words before its duration: "Worked for 22s", "Failed after 2s". */
const statusText: Record<TurnBarView['status'], readonly [label: string, beforeDuration: string]> = {
  working: ['Working', 'for'],
  stopping: ['Stopping', 'after'],
  completed: ['Worked', 'for'],
  interrupted: ['Interrupted', 'after'],
  failed: ['Failed', 'after']
}

/** What follows the duration while the agent only waits for its subagents. */
const waitingForSubagents = 'waiting for subagents'

/** A first Turn whose new worktree Git is still making (GEN-74). */
const creatingWorktree = ['Creating worktree', 'for'] as const

type TurnLineProps = {
  bar: TurnBarView
  /** Work that folds does so behind the line. Omit both to render a static line, as live work has. */
  expanded?: boolean
  onToggle?: () => void
  /** Holds the token tooltip open, for a fixture that shows it. */
  tokensOpen?: boolean
}

/** The token count; pointing at it says how much was read from the cache, was new, or was written. */
function TurnTokens({
  label,
  breakdown,
  open
}: {
  label: string
  breakdown: TurnBarView['tokensBreakdown']
  open?: boolean
}) {
  if (!breakdown) return label
  return (
    <Tooltip open={open}>
      <TooltipTrigger asChild>
        <span data-slot="turn-tokens">{label}</span>
      </TooltipTrigger>
      <TooltipContent side="bottom" align="start">
        <span className="grid grid-cols-[auto_auto] gap-x-4 tabular-nums">
          {breakdown.map((part) => (
            <Fragment key={part.label}>
              <span>{part.label}</span>
              <span className="text-right">{part.value}</span>
            </Fragment>
          ))}
        </span>
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * The line that heads a Turn under the user's message: "Worked for 22s · GPT-6.2 · 18k tokens"
 * at the reply's left edge, quiet and without rules, so the answer leads (D-62). A live line
 * keeps its time still and does not fold; a settled one is a disclosure whose text and chevron answer the
 * pointer. Only a failed or limited Turn carries a mark: "Worked for" already says it finished.
 */
export function TurnLine({ bar, expanded = false, onToggle, tokensOpen }: TurnLineProps) {
  const pausedWork = bar.phase === 'waitingForSubagents' || bar.phase === 'beforeWait'
  const live = !pausedWork && (bar.status === 'working' || bar.status === 'stopping')
  const { duration } = bar
  const now = usePresentationTime('tick', duration?.settledAtMs === null)
  const durationLabel = duration
    ? turnDurationLabel(Math.max(0, Math.floor(((duration.settledAtMs ?? now) - duration.startedAtMs) / 1000)))
    : bar.durationLabel
  const [label, beforeDuration] =
    bar.status === 'working' && bar.phase === 'creatingWorktree'
      ? creatingWorktree
      : statusText[pausedWork ? 'completed' : bar.status]
  const parts = [durationLabel ? `${label} ${beforeDuration} ${durationLabel}` : label]
  if (bar.phase === 'waitingForSubagents') parts.push(waitingForSubagents)
  if (!live && bar.model) parts.push(bar.model)
  const text = (
    <span className="min-w-0 truncate">
      {parts.join(' · ')}
      {!live && bar.tokensLabel ? (
        <>
          {' · '}
          <TurnTokens label={bar.tokensLabel} breakdown={bar.tokensBreakdown} open={tokensOpen} />
        </>
      ) : null}
    </span>
  )
  const className = cn(
    // The padding is room for the focus ring; the margin keeps the text on the reply's edge.
    '-mx-1 flex min-h-control-md min-w-0 items-center gap-1 px-1 text-sm tabular-nums',
    bar.status === 'failed' && !bar.limited ? 'text-destructive' : 'text-chat-foreground-faint'
  )

  const mark = bar.status === 'failed' ? <ActivityMark state={bar.limited ? 'limited' : 'failed'} /> : null

  if (live || !onToggle) {
    return (
      <div data-slot="turn-line" className={cn(className, 'w-full justify-start text-left')}>
        {mark}
        {text}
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
      {mark}
      {text}
      <ChevronRightMdIcon
        aria-hidden="true"
        className={cn('size-3.5 shrink-0 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
      />
    </RowButton>
  )
}
