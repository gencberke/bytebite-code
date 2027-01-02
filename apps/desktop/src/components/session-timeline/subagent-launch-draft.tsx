// PROPOSED, connected in part. The lines (child-work-row.tsx) and the composer's notch
// (subagent-notch.tsx) are in the app; the Turn below, whose launches keep their place when its
// work folds and while its agent waits, needs the engine's launch list and wait state first.
import { useState, type ReactNode } from 'react'
import { ChildWorkGroup, ChildWorkRow, type ChildWorkGroupItem } from './child-work-row'
import type { TurnBarView } from './timeline-view'
import { TurnLine } from './turn-line'

/** The tasks started at one point of a Turn: one line, or two and more under a header. */
export function SubagentLaunches({
  items,
  defaultExpanded
}: {
  items: ChildWorkGroupItem[]
  defaultExpanded?: boolean
}) {
  if (items.length === 1) return <ChildWorkRow {...items[0]!} />
  return <ChildWorkGroup items={items} defaultExpanded={defaultExpanded} />
}

/**
 * A Turn whose launches never move: folding hides the work before and after them and leaves their
 * lines in the same order, so a settled Turn needs no second copy of a running subagent.
 *
 * While the agent only waits for them (`waiting`), its work so far folds as if the Turn had ended and
 * the subagents stand below it, in place of a wait call. The Turn is still open: Stop and the queue
 * stay, and the line says it waits. Once a result lets the agent go on, only its work since then is
 * open below (`current`). The next wait folds that into the same first line, and the Turn's end folds
 * everything under one (owner, 2027-01-02): the split is never saved, so history has one line a Turn.
 */
export function SubagentTurn({
  user,
  bar,
  message,
  before,
  launches,
  after,
  waiting = false,
  current,
  answer,
  defaultExpanded = false
}: {
  user: ReactNode
  bar: TurnBarView
  /** What the agent said before it launched them: in sight until the Turn ends, then part of its work. */
  message?: ReactNode
  /** The Turn's own work up to the launches, and after them. */
  before?: ReactNode
  launches: ChildWorkGroupItem[]
  after?: ReactNode
  waiting?: boolean
  /** What the agent does since its last wait ended, while the Turn still works. */
  current?: { bar: TurnBarView; work: ReactNode }
  answer?: ReactNode
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const showWork = bar.status === 'working' || bar.status === 'stopping' || expanded
  return (
    <section className="flex flex-col gap-3">
      {user}
      <TurnLine
        // The draft borrows the model's place on the line for the waiting words.
        bar={waiting ? { ...bar, model: 'waiting for subagents' } : bar}
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
      />
      {showWork || waiting || current ? message : null}
      <div className="flex flex-col gap-1">
        {showWork ? before : null}
        <SubagentLaunches items={launches} />
        {showWork ? after : null}
      </div>
      {current ? (
        <>
          <TurnLine bar={current.bar} />
          <div className="flex flex-col gap-1">{current.work}</div>
        </>
      ) : null}
      {answer}
    </section>
  )
}
