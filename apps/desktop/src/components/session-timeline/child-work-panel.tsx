import { cn } from '@/lib/class-names'
import { ActivityMark, type ActivityState } from '@/components/ui/activity-mark'
import { ArrowLeftIcon, ArrowRightIcon, ChevronRightMdIcon } from '@/components/ui/icons'
import { memo, useCallback, useId, useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { ChildWorkDetails, ChildWorkMark, ChildWorkMeta } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import { childModelName, childWorkBadge, childWorkPreview, childWorkShowsElapsed, childWorkStateLabel, childWorkWording } from './child-work-wording'

export type SubagentListEntry = {
  child: ChildWorkView
  /** A running child's ticking clock, in place of `elapsedLabel`. */
  elapsed?: ReactNode
  /** Live activity (tool calls, messages, awaiting requests) shown when opened in detail view. */
  activity?: ReactNode
  /** A delegated Session can supply its own chronological detail. */
  details?: ReactNode
  sessionId?: string
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  providerName?: string
  onOpenSession?: () => void
}

function SubagentCount({ count, mark, label }: { count: number; mark: ActivityState; label: string }) {
  if (!count) return null
  return (
    <span className={cn('flex items-center gap-1', (mark === 'done' || mark === 'pending') && 'ml-auto')}>
      <ActivityMark state={mark} className="size-3.5" />
      {count} {label}
    </span>
  )
}

const SubagentListRow = memo(function SubagentListRow({
  entry,
  expanded,
  onToggle,
  onOpen,
  trackFocus
}: {
  entry: SubagentListEntry
  expanded: boolean
  onToggle: (id: string) => void
  onOpen: (id: string) => void
  trackFocus: (row: HTMLButtonElement | null) => void | (() => void)
}) {
  const { child, providerName } = entry
  const reportId = useId()
  const row = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    if (expanded) row.current?.scrollIntoView?.({ block: 'nearest' })
  }, [expanded])
  const status = childWorkStateLabel(child)
  const state = child.state === 'completed' ? 'Completed' : status.charAt(0).toUpperCase() + status.slice(1)
  const preview = expanded || child.state === 'running' ? childWorkPreview(child) : undefined
  const identity = child.model ? childModelName(child.model) : providerName
  const showStatus = !expanded && (!!child.stop || child.state === 'waiting')
  const caption = showStatus ? state : (!expanded && preview) || child.effortLabel
  const elapsed = childWorkShowsElapsed(child.state) && (entry.elapsed ?? child.elapsedLabel)
  return (
    <div ref={row} className={expanded ? 'surface-inset my-1' : undefined}>
      <RowButton
        ref={trackFocus}
        data-child-id={child.id}
        aria-expanded={expanded}
        aria-controls={expanded ? reportId : undefined}
        onClick={() => onToggle(child.id)}
        className="group/child min-h-10 items-start gap-2 px-2 py-2 text-muted-foreground"
      >
        <ChildWorkMark state={childWorkBadge(child)} providerMark={entry.providerMark} className="mt-0.5" />
        <span className="flex min-w-0 flex-1 flex-col gap-1">
          <span className="flex items-start gap-1.5">
            <span
              title={child.title}
              className={cn('min-w-0 text-row font-medium text-foreground', expanded ? 'wrap-anywhere' : 'truncate')}
            >
              {child.title}
            </span>
            <ChevronRightMdIcon
              aria-hidden="true"
              className={cn(
                'mt-0.5 size-3.5 shrink-0 transition motion-reduce:transition-none',
                expanded
                  ? 'rotate-90'
                  : 'can-hover:opacity-0 can-hover:group-hover/child:opacity-100 can-hover:group-focus-visible/child:opacity-100'
              )}
            />
            {elapsed ? <span className="ml-auto shrink-0 text-xs leading-5 tabular-nums">{elapsed}</span> : null}
          </span>
          {identity || caption ? (
            <span className="flex items-baseline gap-1 text-xs">
              {identity ? (
                <span
                  title={identity}
                  className={cn('truncate', !expanded && preview && !showStatus && 'max-w-1/2 shrink-0')}
                >
                  {identity}
                </span>
              ) : null}
              {identity && caption ? <span aria-hidden="true">·</span> : null}
              {caption ? (
                <span
                  className={cn(
                    'truncate',
                    showStatus && 'shrink-0',
                    showStatus && child.state === 'waiting' && 'text-agent-question-text'
                  )}
                >
                  {caption}
                </span>
              ) : null}
            </span>
          ) : null}
          {!showStatus ? <span className="sr-only">{state}</span> : null}
        </span>
      </RowButton>
      {expanded ? (
        <div id={reportId} className="flex flex-col items-start gap-2 pr-3 pb-3 pl-8">
          <span className="text-xs text-muted-foreground">
            {providerName && child.model ? `${providerName} · ` : null}
            {state}
          </span>
          {preview ? <p className="text-row leading-relaxed wrap-anywhere text-foreground">{preview}</p> : null}
          <Button size="xs" variant="ghost" className="-ml-1.5" onClick={() => onOpen(child.id)}>
            {childWorkWording.viewActivity}
            <ArrowRightIcon aria-hidden="true" />
          </Button>
        </div>
      ) : null}
    </div>
  )
})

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

/** A report expands locally. Only View activity or a chat link opens the full detail. */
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
  const [expandedId, setExpandedId] = useState<string>()
  const toggle = useCallback((id: string) => setExpandedId((current) => (current === id ? undefined : id)), [])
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
        key={selected?.sessionId ?? selectedId}
        child={selected?.child}
        elapsed={selected?.elapsed}
        details={selected?.details}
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

  const waiting: SubagentListEntry[] = []
  const running: SubagentListEntry[] = []
  const settled: SubagentListEntry[] = []
  let failed = 0
  let neutral = false
  for (const entry of entries) {
    const { state } = entry.child
    if (state === 'waiting') waiting.push(entry)
    else if (state === 'running') running.push(entry)
    else {
      settled.push(entry)
      if (state === 'failed') failed++
      else if (state !== 'completed') neutral = true
    }
  }
  return (
    <div
      ref={list}
      data-slot="subagents-panel"
      onClickCapture={rememberRetry}
      className="min-h-0 flex-1 overflow-y-auto px-3 pt-1 pb-4"
    >
      {entries.length ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 px-2 py-3 text-xs text-muted-foreground tabular-nums">
          <SubagentCount
            count={waiting.length}
            mark={waiting.some(({ child }) => child.waitingFor !== 'answer') ? 'needs-approval' : 'needs-answer'}
            label="waiting"
          />
          <SubagentCount count={running.length} mark="working" label="running" />
          <SubagentCount count={failed} mark="error" label="failed" />
          <SubagentCount
            count={settled.length - failed}
            mark={neutral ? 'pending' : 'done'}
            label={neutral ? 'done' : 'completed'}
          />
        </div>
      ) : (
        <p className="px-2 py-3 text-xs text-muted-foreground">{childWorkWording.noSubagents}</p>
      )}
      {[...waiting, ...running, ...settled].map((entry) => (
        <SubagentListRow
          key={entry.child.id}
          entry={entry}
          expanded={entry.child.id === expandedId}
          onToggle={toggle}
          onOpen={open}
          trackFocus={trackFocus}
        />
      ))}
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
  details,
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
  /** A delegated Session can supply its own chronological detail. */
  details?: ReactNode
  /** A delegated child's provider mark (GEN-69). */
  providerMark?: ReactNode
  /** Open a delegated child's own Session (GEN-69). */
  onOpenSession?: () => void
  /** Return to the list inside the `Subagents` tab. */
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
        {details ?? (child ? <ChildWorkDetails child={child} activity={activity} /> : activity)}
      </div>
    </div>
  )
}
