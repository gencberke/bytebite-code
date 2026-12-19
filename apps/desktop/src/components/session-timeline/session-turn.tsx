import { useEffect, useState, type ReactNode } from 'react'
import { TurnLine } from './turn-line'
import type { TurnBarView } from './timeline-view'

type SessionTurnProps = {
  /** The user's message, or for a Turn the provider began, the line naming the task that ended. */
  user: ReactNode
  bar: TurnBarView
  /** Reasoning, tool runs and interim replies. Hidden behind the line once the turn settles. */
  work: ReactNode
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

/** One Turn in the timeline. A running turn shows all its work; a settled one folds it. */
export function SessionTurn({
  user,
  bar,
  work,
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
  const showWork = live || expanded

  return (
    <section data-slot="session-turn" className="flex flex-col gap-3">
      {user}
      <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded((value) => !value)} />
      {showWork && (
        <div data-slot="turn-work" className="flex flex-col gap-1">
          {work}
        </div>
      )}
      {kept}
      {answer}
      {changes}
      {footer}
    </section>
  )
}
