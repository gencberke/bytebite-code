import { ArrowLeftIcon } from '@/components/ui/icons'
import { memo, useCallback, useLayoutEffect, useRef, type MouseEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ChildWorkDetails, ChildWorkMark, ChildWorkMeta, ChildWorkSummary } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import { childModelName, childWorkBadge, childWorkSettled, childWorkWording } from './child-work-wording'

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

/** The title and clock share the first line. The second identifies the state and latest work. */
const SubagentListRow = memo(function SubagentListRow({
  entry,
  onOpen,
  trackFocus
}: {
  entry: SubagentListEntry
  onOpen: (id: string) => void
  trackFocus: (row: HTMLButtonElement | null) => void | (() => void)
}) {
  const { child } = entry
  return (
    <RowButton ref={trackFocus} data-child-id={child.id} onClick={() => onOpen(child.id)} className="items-start gap-2 px-2 py-2 text-muted-foreground">
      <ChildWorkMark
        state={childWorkBadge(child)}
        providerMark={entry.providerMark}
        className="mt-0.5 text-muted-foreground"
      />
      <ChildWorkSummary child={child} elapsed={entry.elapsed} />
    </RowButton>
  )
})

function SubagentListSection({ heading, children }: { heading: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-1">
      <h3 className="px-2 text-label text-muted-foreground tabular-nums">{heading}</h3>
      <div className="surface-inset flex flex-col">{children}</div>
    </section>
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
  // Capture focus before removal, while the browser still knows the active row.
  const focusedRow = useRef<HTMLButtonElement | null>(null)
  const trackFocus = useCallback((row: HTMLButtonElement | null) => {
    if (!row) return
    return () => {
      if (document.activeElement === row) focusedRow.current = row
    }
  }, [])
  useLayoutEffect(() => {
    const row = focusedRow.current
    if (!row || row.isConnected) return
    focusedRow.current = null
    if (!selectedId && document.activeElement === document.body && row.dataset.childId)
      list.current?.querySelector<HTMLButtonElement>(`button[data-child-id="${CSS.escape(row.dataset.childId)}"]`)?.focus()
  }, [entries, selectedId])
  const open = useCallback((id: string) => {
    listScroll.current = list.current?.scrollTop ?? 0
    openedFromList.current = true
    onSelect(id)
  }, [onSelect])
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

  return (
    <div
      ref={list}
      data-slot="subagents-panel"
      onClickCapture={rememberRetry}
      className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-2"
    >
      <SubagentListSection heading={childWorkWording.activeHeading(active.length)}>
        {active.length ? (
          active.map((entry) => (
            <SubagentListRow key={entry.child.id} entry={entry} onOpen={open} trackFocus={trackFocus} />
          ))
        ) : (
          <p className="flex h-control-md items-center px-2 text-xs text-muted-foreground">
            {childWorkWording.noActive}
          </p>
        )}
      </SubagentListSection>
      {done.length ? (
        <SubagentListSection heading={childWorkWording.doneHeading(done.length)}>
          {done.map((entry) => (
            <SubagentListRow key={entry.child.id} entry={entry} onOpen={open} trackFocus={trackFocus} />
          ))}
        </SubagentListSection>
      ) : null}
      {feedback}
    </div>
  )
}

function ChildSettings({ child }: { child: ChildWorkView }) {
  const model = child.model && childModelName(child.model)
  const effort = child.effortLabel
  const missing = childWorkWording.notReported
  return (
    <dl
      className="flex min-w-0 items-baseline gap-1.5 text-xs text-muted-foreground"
      title={`Model · ${model ?? missing}\nEffort · ${effort ?? missing}`}
    >
      <div className={model || !effort ? 'min-w-0 truncate' : 'sr-only'}>
        <dt className="sr-only">Model</dt>
        <dd className="truncate">{model ?? missing}</dd>
      </div>
      <div className={effort ? 'flex min-w-0 items-baseline gap-1.5' : 'sr-only'}>
        <dt className={model && effort ? undefined : 'sr-only'}>
          <span className="sr-only">Effort</span>
          {model && effort ? <span aria-hidden="true">·</span> : null}
        </dt>
        <dd className="truncate">{effort ?? missing}</dd>
      </div>
    </dl>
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
      <div className="flex shrink-0 items-start gap-1.5 border-b border-border py-2 pr-4 pl-2">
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
              state={childWorkBadge(child)}
              providerMark={providerMark}
              className="mt-1 text-muted-foreground"
            />
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <h3 className="line-clamp-3 text-sm font-medium wrap-anywhere text-foreground" title={child.title}>
                {child.title}
              </h3>
              <ChildSettings child={child} />
            </div>
            <div className="flex max-w-1/2 flex-col items-end text-right">
              <ChildWorkMeta
                child={child}
                elapsed={elapsed}
                className="min-h-control-2xs max-w-full text-muted-foreground"
              />
              {onOpenSession ? (
                <Button
                  variant="link"
                  size="xs"
                  className="-mr-1 px-1 text-row font-medium text-foreground"
                  onClick={onOpenSession}
                >
                  {childWorkWording.openSessionLabel}
                </Button>
              ) : null}
            </div>
          </>
        ) : null}
      </div>
      {/* The child's own work reads page by page as the reader scrolls, as a Turn's does. */}
      <div data-slot="child-work-scroll" data-history-scroll className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
        {child ? <ChildWorkDetails child={child} activity={activity} /> : activity}
      </div>
    </div>
  )
}
