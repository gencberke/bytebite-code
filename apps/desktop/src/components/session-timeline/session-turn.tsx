import { useState, type ReactNode } from 'react'
import { TurnBar } from './turn-bar'
import type { TurnBarView } from './timeline-view'

type SessionTurnProps = {
  user: ReactNode
  bar: TurnBarView
  /** Reasoning, tool runs and interim replies. Hidden behind the bar once the turn settles. */
  work: ReactNode
  /** Items that stay visible when the turn folds: plans, task lists, notices. */
  kept?: ReactNode
  /** The final reply, always visible. */
  answer?: ReactNode
  defaultExpanded?: boolean
}

/** One Turn in the timeline. A running turn shows all its work; a settled one folds it. */
export function SessionTurn({ user, bar, work, kept, answer, defaultExpanded = false }: SessionTurnProps) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const live = bar.status === 'working' || bar.status === 'stopping'
  const showWork = live || expanded

  return (
    <section data-slot="session-turn" className="flex flex-col gap-3">
      {user}
      <TurnBar bar={bar} expanded={expanded} onToggle={() => setExpanded((value) => !value)} />
      {showWork && (
        <div data-slot="turn-work" className="flex flex-col gap-1">
          {work}
        </div>
      )}
      {kept}
      {answer}
    </section>
  )
}
