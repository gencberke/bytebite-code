import { ArrowCurvedRightIcon, ArrowLeftIcon, StopCircleIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ChildWorkDetails, ChildWorkMark, ChildWorkMeta } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import { childWorkSettled, childWorkShowsElapsed, childWorkVisualState, childWorkWording } from './child-work-wording'

export type SubagentListEntry = {
  child: ChildWorkView
  /** A running child's ticking clock, in place of `elapsedLabel`. */
  elapsed?: ReactNode
  /** Live activity (tool calls, messages, awaiting requests) shown when opened in detail view. */
  activity?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  onStop?: () => void
  onOpenSession?: () => void
}

function SubagentListRow({ entry, onOpen }: { entry: SubagentListEntry; onOpen: () => void }) {
  const { child } = entry
  const visual = childWorkVisualState(child.state)
  return (
    <RowButton onClick={onOpen} className="flex w-full items-center gap-2 rounded-md px-2 py-2 text-left">
      <ChildWorkMark state={visual} providerMark={entry.providerMark} className="text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate text-sm text-foreground">{child.title}</span>
      <ChildWorkMeta child={child} elapsed={entry.elapsed} className="text-muted-foreground" />
    </RowButton>
  )
}

/**
 * The `Subagents` right side-panel tab (GEN-308): shows either the `Active · N` / `Done · N`
 * list of subagents for the current Session, or — when one is selected from the list or clicked
 * in the chat Turn — drills into that subagent's detail view with a `←` back button.
 */
export function SubagentsPanel({
  entries,
  selectedId,
  onSelect,
  onBack
}: {
  entries: SubagentListEntry[]
  /** When set, renders the drilled-in detail view for that subagent. */
  selectedId?: string
  onSelect: (id: string) => void
  onBack: () => void
}) {
  const selected = selectedId ? entries.find((entry) => entry.child.id === selectedId) : undefined
  if (selected) {
    return (
      <ChildWorkPanel
        child={selected.child}
        elapsed={selected.elapsed}
        activity={selected.activity}
        providerMark={selected.providerMark}
        onStop={selected.onStop}
        onOpenSession={selected.onOpenSession}
        onBack={onBack}
      />
    )
  }

  const active = entries.filter((entry) => !childWorkSettled(entry.child.state))
  const done = entries.filter((entry) => childWorkSettled(entry.child.state))

  return (
    <div data-slot="subagents-panel" className="flex min-h-0 flex-1 flex-col overflow-y-auto px-2 py-3">
      <section className="flex flex-col gap-1">
        <h3 className="px-2 text-xs font-medium text-muted-foreground tabular-nums">Active · {active.length}</h3>
        {active.length ? (
          <div className="flex flex-col gap-0.5">
            {active.map((entry) => (
              <SubagentListRow key={entry.child.id} entry={entry} onOpen={() => onSelect(entry.child.id)} />
            ))}
          </div>
        ) : (
          <p className="px-2 py-2 text-xs text-muted-foreground">No active subagents</p>
        )}
      </section>
      {done.length ? (
        <section className="mt-4 flex flex-col gap-1">
          <h3 className="px-2 text-xs font-medium text-muted-foreground tabular-nums">Done · {done.length}</h3>
          <div className="flex flex-col gap-0.5">
            {done.map((entry) => (
              <SubagentListRow key={entry.child.id} entry={entry} onOpen={() => onSelect(entry.child.id)} />
            ))}
          </div>
        </section>
      ) : null}
    </div>
  )
}

/**
 * Drilled-in detail view for one subagent inside the `Subagents` right side-panel tab (GEN-308).
 * Header: `←` back to list, unified subagent mark, title, model/usage (or state) on the right,
 * and Stop / Open Session actions when applicable.
 */
export function ChildWorkPanel({
  child,
  elapsed,
  activity,
  providerMark,
  onStop,
  onOpenSession,
  onBack
}: {
  child: ChildWorkView
  /** A running child's ticking clock, in place of `elapsedLabel`. */
  elapsed?: ReactNode
  /** The child's own Items (tool runs, messages, awaiting requests, nested subagents). */
  activity?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  /** Stop the subagent when it is running and stoppable. */
  onStop?: () => void
  /** Open a delegated child's own Session (GEN-69). */
  onOpenSession?: () => void
  /** Return to the `Active` / `Done` list inside the `Subagents` tab. */
  onBack?: () => void
}) {
  const visual = childWorkVisualState(child.state)
  const live = !childWorkSettled(child.state)
  const canStop = Boolean(onStop && live && child.stop !== 'sent')
  return (
    <div data-slot="child-work-panel" data-child-id={child.id} className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-2 py-2">
        <div className="flex min-w-0 flex-1 items-center gap-1.5">
          {onBack ? (
            <IconButton
              size="xs"
              label="Back to subagents"
              tooltip="Back to subagents"
              onClick={onBack}
              className="text-muted-foreground"
            >
              <ArrowLeftIcon />
            </IconButton>
          ) : null}
          <ChildWorkMark state={visual} providerMark={providerMark} className="text-muted-foreground" />
          <h3 className="min-w-0 truncate text-sm font-medium text-foreground">{child.title}</h3>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {child.usageLabel ? (
            <span className="truncate text-xs text-muted-foreground tabular-nums">{child.usageLabel}</span>
          ) : childWorkShowsElapsed(child.state) && (elapsed ?? child.elapsedLabel) ? (
            <span className="text-xs text-muted-foreground tabular-nums">{elapsed ?? child.elapsedLabel}</span>
          ) : null}
          {onOpenSession ? (
            <Button variant="outline" size="xs" onClick={onOpenSession}>
              <ArrowCurvedRightIcon aria-hidden="true" className="size-3.5" />
              {childWorkWording.openSessionLabel}
            </Button>
          ) : null}
          {canStop ? (
            <Button variant="outline" size="xs" onClick={onStop}>
              <StopCircleIcon aria-hidden="true" className="size-3.5" />
              {child.stop === 'unconfirmed' ? childWorkWording.stopAgainLabel : childWorkWording.stopLabel}
            </Button>
          ) : null}
        </div>
      </div>
      {/* The child's own work reads page by page as the reader scrolls, as a Turn's does. */}
      <div data-slot="history-scroll" className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        <ChildWorkDetails child={child} activity={activity} />
      </div>
    </div>
  )
}
