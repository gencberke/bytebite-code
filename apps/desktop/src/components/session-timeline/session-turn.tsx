import { useEffect, useState, type ReactNode } from 'react'
import { TurnLine } from './turn-line'
import type { TurnBarView, TurnSplitView } from './timeline-view'
import { cn } from '@/lib/class-names'

type SessionTurnProps = {
  /** The user's message, or for a Turn the provider began, the line naming the task that ended. */
  user: ReactNode
  bar: TurnBarView
  /**
   * Reasoning, tool runs and interim replies. Hidden behind the line once the turn settles. A Turn
   * that can be split at a wait takes whether all its work is open and the line heading the work
   * since the wait, which stands where that work begins.
   */
  work: ReactNode | ((open: boolean, current: ReactNode) => ReactNode)
  /**
   * The subagents the Turn launched, shown in place of its work while that is folded. It stays
   * mounted either way, so the lines stand the moment the work folds.
   */
  launches?: (shown: boolean) => ReactNode
  /** The Turn is open, and its agent waits or waited for its subagents. */
  split?: TurnSplitView
  /** Items that stay visible when the turn folds: plans and notices. */
  kept?: ReactNode
  /** The final reply, always visible. */
  answer?: ReactNode
  /** The Turn's measured changes, below the reply. */
  changes?: ReactNode
  /** Work outcomes shown below the answer and changes, even when folded. */
  footer?: ReactNode
  defaultExpanded?: boolean
  revealWork?: string
}

/**
 * One Turn in the timeline. A running turn shows all its work; a settled one folds it. While the
 * agent waits for its subagents the work so far folds too, and what it does afterwards stands below
 * them; the Turn's end folds everything under its one line (owner, 2027-01-02).
 */
export function SessionTurn({
  user,
  bar,
  work,
  launches,
  split,
  kept,
  answer,
  changes,
  footer,
  revealWork,
  defaultExpanded = false
}: SessionTurnProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  useEffect(() => {
    if (revealWork) setExpanded(true)
  }, [revealWork])
  const live = bar.status === 'working' || bar.status === 'stopping'
  const open = (live && !split) || expanded

  return (
    <section data-slot="session-turn" className="flex flex-col gap-3">
      {user}
      <TurnLine
        bar={split?.before ?? bar}
        expanded={expanded}
        onToggle={live && !split ? undefined : () => setExpanded((value) => !value)}
      />
      {launches?.(!open)}
      {(open || split) && (
        <div
          data-slot="turn-work"
          className={cn(
            'flex flex-col gap-1',
            // Nothing stands below the subagents while the agent only waits.
            !open && 'not-has-[[data-slot],[data-history-entry]]:hidden'
          )}
        >
          {typeof work === 'function'
            ? work(
                open,
                split?.current ? (
                  <div key="current" data-slot="turn-current" className={open ? 'my-2' : 'mb-2'}>
                    <TurnLine bar={split.current} />
                  </div>
                ) : null
              )
            : work}
        </div>
      )}
      {kept}
      {answer}
      {changes}
      {footer}
    </section>
  )
}
