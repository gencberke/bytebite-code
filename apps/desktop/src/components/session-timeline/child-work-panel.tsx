import { ArrowCurvedRightIcon, ArrowLeftIcon } from '@/components/ui/icons'
import { useLayoutEffect, useRef, type MouseEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ChildWorkDetails, ChildWorkMark, ChildWorkMeta } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import { childWorkBadge, childWorkSettled, childWorkWording } from './child-work-wording'

export type SubagentListEntry = {
  child: ChildWorkView
  /** A running child's ticking clock, in place of `elapsedLabel`. */
  elapsed?: ReactNode
  /** Live activity (tool calls, messages, awaiting requests) shown when opened in detail view. */
  activity?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  onOpenSession?: () => void
}

/** A list row in the shape of the Changes and Files rows beside it. */
function SubagentListRow({ entry, onOpen }: { entry: SubagentListEntry; onOpen: () => void }) {
  const { child } = entry
  return (
    <RowButton
      data-child-id={child.id}
      onClick={onOpen}
      className="h-control-md w-full gap-2 rounded-none px-3 text-xs"
    >
      <ChildWorkMark
        state={childWorkBadge(child.state)}
        providerMark={entry.providerMark}
        className="text-muted-foreground"
      />
      <span className="min-w-0 flex-1 truncate text-foreground">{child.title}</span>
      <ChildWorkMeta child={child} elapsed={entry.elapsed} className="text-muted-foreground" />
    </RowButton>
  )
}

/** A list heading in the shape of the Changes tab's layer headings. */
function SubagentListHeading({ children }: { children: ReactNode }) {
  return (
    <h3 className="flex h-control-xs items-center px-3 pt-2 text-xs font-medium text-muted-foreground tabular-nums">
      {children}
    </h3>
  )
}

/** The first remaining row in the restored viewport when the opener left the list. */
function firstVisibleChild(list: HTMLDivElement) {
  const rows = list.querySelectorAll<HTMLButtonElement>('button[data-child-id]')
  if (!list.scrollTop) return rows[0]
  const viewport = list.getBoundingClientRect()
  for (const row of rows) {
    const bounds = row.getBoundingClientRect()
    if (bounds.bottom > viewport.top && bounds.top < viewport.bottom) return row
  }
  return rows[0]
}

/**
 * The `Subagents` right side-panel tab (GEN-308): shows either the `Active · N` / `Done · N`
 * list of subagents for the current Session, or — when one is selected from the list or clicked
 * in the chat Turn — drills into that subagent's detail view with a `←` back button. Focus moves
 * to Back when a list row opens a detail, and back to that row, at the list's scroll, on Back.
 */
export function SubagentsPanel({
  entries,
  selectedId,
  onSelect,
  onBack,
  feedback
}: {
  entries: SubagentListEntry[]
  /** When set, renders the drilled-in detail view for that subagent. */
  selectedId?: string
  onSelect: (id: string) => void
  onBack: () => void
  feedback?: ReactNode
}) {
  const list = useRef<HTMLDivElement>(null)
  const listScroll = useRef(0)
  const openedFromList = useRef(false)
  const returnTo = useRef<{ id?: string; from: Element | null }>(undefined)
  const selected = selectedId ? entries.find((entry) => entry.child.id === selectedId) : undefined
  const emptyWithFeedback = !entries.length && !!feedback
  useLayoutEffect(() => {
    if (list.current && !emptyWithFeedback) list.current.scrollTop = listScroll.current
  }, [selectedId, emptyWithFeedback])
  useLayoutEffect(() => {
    const request = returnTo.current
    if (!request) return
    if (selectedId) {
      if (selectedId !== request.id || request.from === null) returnTo.current = undefined
      return
    }
    const element = list.current
    if (!element) return
    const focused = document.activeElement
    if (focused && focused !== document.body && focused !== request.from) {
      returnTo.current = undefined
      return
    }
    const original =
      request.id && element.querySelector<HTMLButtonElement>(`[data-child-id="${CSS.escape(request.id)}"]`)
    const retry = element.querySelector<HTMLButtonElement>('[data-slot="history-content"] button')
    const target = original || firstVisibleChild(element) || retry
    if (target) {
      returnTo.current = undefined
      target.focus()
    } else if (emptyWithFeedback) {
      // The pending list owns focus until a row arrives or the reader moves away.
      element.focus({ preventScroll: true })
      request.from = element
    } else {
      returnTo.current = undefined
    }
  }, [selectedId, entries, feedback, emptyWithFeedback])
  if (selectedId) {
    return (
      <ChildWorkPanel
        key={selectedId}
        child={selected?.child}
        elapsed={selected?.elapsed}
        activity={selected ? selected.activity : feedback}
        providerMark={selected?.providerMark}
        onOpenSession={selected?.onOpenSession}
        focusBack={openedFromList.current}
        onBack={() => {
          openedFromList.current = false
          returnTo.current = { id: selectedId, from: document.activeElement }
          onBack()
        }}
      />
    )
  }

  const rememberRetry = (event: MouseEvent<HTMLDivElement>) => {
    const button = (event.target as Element).closest('[data-slot="history-content"] button')
    if (button && button === document.activeElement) returnTo.current = { from: button }
  }
  if (emptyWithFeedback)
    return (
      <div ref={list} tabIndex={-1} onClickCapture={rememberRetry}>
        {feedback}
      </div>
    )

  const active = entries.filter((entry) => !childWorkSettled(entry.child.state))
  const done = entries.filter((entry) => childWorkSettled(entry.child.state))
  const open = (id: string) => {
    listScroll.current = list.current?.scrollTop ?? 0
    openedFromList.current = true
    onSelect(id)
  }

  return (
    <div
      ref={list}
      data-slot="subagents-panel"
      onClickCapture={rememberRetry}
      className="flex min-h-0 flex-1 flex-col overflow-y-auto pb-2"
    >
      <section className="flex flex-col">
        <SubagentListHeading>{childWorkWording.activeHeading(active.length)}</SubagentListHeading>
        {active.length ? (
          active.map((entry) => (
            <SubagentListRow key={entry.child.id} entry={entry} onOpen={() => open(entry.child.id)} />
          ))
        ) : (
          <p className="flex h-control-md items-center px-3 text-xs text-muted-foreground">
            {childWorkWording.noActive}
          </p>
        )}
      </section>
      {done.length ? (
        <section className="flex flex-col">
          <SubagentListHeading>{childWorkWording.doneHeading(done.length)}</SubagentListHeading>
          {done.map((entry) => (
            <SubagentListRow key={entry.child.id} entry={entry} onOpen={() => open(entry.child.id)} />
          ))}
        </section>
      ) : null}
      {feedback}
    </div>
  )
}

/**
 * Drilled-in detail view for one subagent inside the `Subagents` right side-panel tab (GEN-308).
 * Header: `←` back to list, the subagent's mark, title, and its state in words with its time; a
 * subagent stops through its parent's Stop, as in its provider's own app (owner, 2026-12-06).
 */
export function ChildWorkPanel({
  child,
  elapsed,
  activity,
  providerMark,
  onOpenSession,
  onBack,
  focusBack = false
}: {
  child?: ChildWorkView
  /** A running child's ticking clock, in place of `elapsedLabel`. */
  elapsed?: ReactNode
  /** The child's own Items (tool runs, messages, awaiting requests, nested subagents). */
  activity?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  /** Open a delegated child's own Session (GEN-69). */
  onOpenSession?: () => void
  /** Return to the `Active` / `Done` list inside the `Subagents` tab. */
  onBack?: () => void
  /** Opened from the list: Back takes focus, as the row that opened it had it. */
  focusBack?: boolean
}) {
  const back = useRef<HTMLButtonElement>(null)
  useLayoutEffect(() => {
    if (focusBack) back.current?.focus()
  }, [focusBack])
  // Retry disappears as the detail read starts. Move keyboard focus
  // immediately, so a later response cannot steal it from the reader.
  const retryDetail = (event: MouseEvent<HTMLDivElement>) => {
    const retry = (event.target as Element).closest('[data-slot="history-content"] button')
    if (!child && retry && retry === document.activeElement) back.current?.focus({ preventScroll: true })
  }
  return (
    <div
      data-slot="child-work-panel"
      data-child-id={child?.id}
      className="flex min-h-0 flex-1 flex-col"
      onClickCapture={retryDetail}
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border px-2 py-2">
        <div className="flex min-w-0 flex-1 items-center gap-1.5">
          {onBack ? (
            <IconButton
              ref={back}
              size="xs"
              label={childWorkWording.backToList}
              tooltip={childWorkWording.backToList}
              onClick={onBack}
              className="text-muted-foreground"
            >
              <ArrowLeftIcon />
            </IconButton>
          ) : null}
          {child ? (
            <>
              <ChildWorkMark
                state={childWorkBadge(child.state)}
                providerMark={providerMark}
                className="text-muted-foreground"
              />
              <h3 className="min-w-0 truncate text-sm font-medium text-foreground">{child.title}</h3>
            </>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {child ? <ChildWorkMeta child={child} elapsed={elapsed} className="text-muted-foreground" /> : null}
          {onOpenSession ? (
            <Button variant="outline" size="xs" onClick={onOpenSession}>
              <ArrowCurvedRightIcon aria-hidden="true" />
              {childWorkWording.openSessionLabel}
            </Button>
          ) : null}
        </div>
      </div>
      {/* The child's own work reads page by page as the reader scrolls, as a Turn's does. */}
      <div data-slot="child-work-scroll" data-history-scroll className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        {child ? <ChildWorkDetails child={child} activity={activity} /> : activity}
      </div>
    </div>
  )
}
