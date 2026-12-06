import { ChevronRightMdIcon, FollowupIcon, RobotIcon } from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { WorkingRing } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import { ChatMarkdown } from './chat-markdown'
import type { ChildWorkView } from './child-work-view'
import {
  childWorkEndPhrase,
  childWorkGroupCounts,
  childWorkGroupSummary,
  childWorkKind,
  childWorkOutcomeNote,
  childWorkPlainLine,
  childWorkSettled,
  childWorkShowsElapsed,
  childWorkStateLabel,
  childWorkUnreportedNote,
  childWorkVisualState,
  childWorkWording,
  type ChildWorkVisualState
} from './child-work-wording'
import { DisclosureRow } from './disclosure-row'
import { useFold } from './timeline-detail'

/** The rail that marks nesting, as under a tool run's header (STYLEGUIDE, Surfaces). */
const nestedClass = 'ml-3 flex flex-col border-l border-chat-code-border pl-3'

/**
 * The leading subagent icon (GEN-308): full-size monochrome harness icon (or RobotIcon fallback)
 * with a small overlapping state badge anchored at the bottom-right corner (`bg-panel` halo so
 * it stays crisp over the harness mark in light and dark).
 */
export function ChildWorkMark({
  state,
  providerMark,
  className
}: {
  state?: ChildWorkVisualState
  /** The provider's monochrome harness icon (OpenAI / Claude / Antigravity). */
  providerMark?: ReactNode
  className?: string
}) {
  return (
    <span
      data-slot="child-work-mark"
      data-state={state}
      className={cn('relative inline-flex size-4 shrink-0 items-center justify-center', className)}
    >
      {providerMark ?? <RobotIcon aria-hidden="true" className="size-3.5 shrink-0" />}
      {state === 'running' ? (
        <span className="absolute -right-0.5 -bottom-0.5 flex size-2.5 items-center justify-center rounded-full bg-panel">
          <WorkingRing className="size-2 text-agent-working" />
        </span>
      ) : null}
      {state === 'waiting' ? (
        <span
          aria-hidden="true"
          className="absolute -right-0.5 -bottom-0.5 size-1.5 rounded-full bg-agent-question ring-2 ring-panel"
        />
      ) : null}
      {state === 'failed' ? (
        <span
          aria-hidden="true"
          className="absolute -right-0.5 -bottom-0.5 size-1.5 rounded-full bg-destructive ring-2 ring-panel"
        />
      ) : null}
      {state === 'done' ? (
        <span
          aria-hidden="true"
          className="absolute -right-0.5 -bottom-0.5 size-1.5 rounded-full bg-status-success ring-2 ring-panel"
        />
      ) : null}
    </span>
  )
}

/**
 * Quiet meta at the row's end: state label (4 states: running, awaiting approval/answer, done,
 * failed), then elapsed duration when meaningful.
 */
export function ChildWorkMeta({ child, className }: { child: ChildWorkView; className?: string }) {
  const visual = childWorkVisualState(child.state)
  return (
    <span className={cn('flex shrink-0 items-center gap-2 text-xs tabular-nums', className)}>
      <span
        data-slot="child-work-state"
        data-state={visual}
        className={cn(
          visual === 'waiting' && !child.stop && 'text-agent-question-text pulse-once',
          visual === 'failed' && 'text-destructive'
        )}
      >
        {childWorkStateLabel(child)}
      </span>
      {child.elapsedLabel && childWorkShowsElapsed(child.state) ? <span>{child.elapsedLabel}</span> : null}
    </span>
  )
}

/**
 * The muted kind, then the title, which keeps its room before any progress does; a child on
 * another provider ends with that provider's mark in the faint step.
 */
export function ChildWorkLabel({
  child,
  inGroup = false,
  providerMark
}: {
  child: ChildWorkView
  inGroup?: boolean
  /** A delegated child's provider mark (GEN-69), drawn by the caller in the faint step. */
  providerMark?: ReactNode
}) {
  const kind = inGroup && !child.role ? null : childWorkKind(child)
  return (
    <>
      {kind ? <span className="shrink-0">{kind}</span> : null}
      <span className="min-w-0 truncate text-chat-foreground">{child.title}</span>
      {providerMark}
    </>
  )
}

/** The child's own text, at the reading size of activity rather than of a reply. */
export function ChildWorkMessage({ text }: { text: string }) {
  return <ChatMarkdown text={text} className="px-1 text-sm text-chat-foreground" />
}

/** New work the parent gave a child that had settled; its earlier work and result stay above it. */
export function ChildWorkNewInput({ text }: { text: string }) {
  return (
    <div className="flex min-h-control-sm min-w-0 items-center gap-1 px-1 text-sm text-chat-foreground-faint">
      <span className="flex size-4 shrink-0 items-center justify-center">
        <FollowupIcon aria-hidden="true" className="size-3.5" />
      </span>
      <span className="min-w-0 truncate">
        <span className="text-chat-foreground">{childWorkWording.newWork}</span> {childWorkPlainLine(text)}
      </span>
    </div>
  )
}

/** The brief, folded to three lines with a fade when longer, and a control to read all of it. */
export function ChildWorkBrief({ text }: { text: string }) {
  const bodyRef = useRef<HTMLDivElement>(null)
  const [overflows, setOverflows] = useState(false)
  const [unfolded, setUnfolded] = useState(false)
  useLayoutEffect(() => {
    const body = bodyRef.current
    if (body) setOverflows(body.scrollHeight > body.clientHeight + 1)
  }, [text])
  const folded = overflows && !unfolded
  return (
    <div className="flex flex-col items-start">
      {/* Cut by height, not by line clamp, so a list or code block fades out instead of breaking mid-block. */}
      <div ref={bodyRef} className={cn('w-full', !unfolded && 'max-h-16 overflow-hidden', folded && 'mask-b-from-60%')}>
        <ChatMarkdown text={text} className="px-1 text-sm text-chat-foreground-faint" />
      </div>
      {overflows ? (
        <Button
          variant="ghost"
          size="xs"
          aria-expanded={unfolded}
          onClick={() => setUnfolded((value) => !value)}
          className="text-chat-foreground-faint"
        >
          {unfolded ? childWorkWording.showLess : childWorkWording.showFullBrief}
        </Button>
      ) : null}
    </div>
  )
}

/**
 * What a child did (rendered inside the right side panel detail tab, GEN-308): the brief it was
 * given, its own work, its result or failure, any outcome/unreported note, and its model/usage.
 */
export function ChildWorkDetails({
  child,
  activity
}: {
  child: ChildWorkView
  /** The child's own Items, composed from the timeline's composites. */
  activity?: ReactNode
}) {
  const outcomeNote = childWorkOutcomeNote(child)
  return (
    <div className="flex flex-col gap-3">
      {child.brief ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-xs font-medium text-muted-foreground">{childWorkWording.briefHeading}</h4>
          <ChildWorkBrief text={child.brief} />
        </section>
      ) : null}
      {activity ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-xs font-medium text-muted-foreground">{childWorkWording.workHeading}</h4>
          <div className="flex flex-col gap-1">{activity}</div>
        </section>
      ) : null}
      {child.result && childWorkSettled(child.state) ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-xs font-medium text-muted-foreground">{childWorkWording.resultHeading}</h4>
          <ChildWorkMessage text={child.result} />
        </section>
      ) : null}
      {child.failure ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-xs font-medium text-destructive">{childWorkWording.failureHeading}</h4>
          <p className="px-1 text-sm whitespace-pre-wrap text-destructive">{child.failure}</p>
        </section>
      ) : null}
      {outcomeNote ? <p className="px-1 text-xs text-muted-foreground">{outcomeNote}</p> : null}
      {child.unreported ? (
        <p className="px-1 text-xs text-muted-foreground">{childWorkUnreportedNote(child.unreported, child.state)}</p>
      ) : null}
      {child.usageLabel ? (
        <p className="truncate px-1 text-xs text-muted-foreground tabular-nums">{child.usageLabel}</p>
      ) : null}
    </div>
  )
}

/**
 * One subagent in the parent's Turn (GEN-308): a single compact tool-like row showing the
 * unified subagent mark, kind, title, optional live progress when there is room, and the 4-state
 * meta. It never expands inline in the chat; clicking opens its detail in the right side panel.
 */
export function ChildWorkRow({
  child,
  selected = false,
  onSelect,
  providerMark,
  inGroup = false
}: {
  child: ChildWorkView
  /** True when this subagent is currently open in the right side panel. */
  selected?: boolean
  /** Opens or focuses this subagent's detail tab in the right side panel. */
  onSelect?: () => void
  /** A delegated child on another provider shows that provider's mark after its title. */
  providerMark?: ReactNode
  /** A line under a group's header. */
  inGroup?: boolean
  /** Retained for screen wiring compatibility until side-panel tab wiring lands. */
  activity?: ReactNode
  onStop?: () => void
  onOpenSession?: () => void
  defaultExpanded?: boolean
}) {
  const visual = childWorkVisualState(child.state)
  return (
    <div data-slot="child-work-row" data-child-id={child.id} className="@container/child flex flex-col">
      <RowButton
        variant="quiet"
        data-current={selected || undefined}
        aria-label={childWorkWording.openDetails(child.title)}
        onClick={onSelect}
        className={cn(
          'group/child min-h-control-sm min-w-0 gap-2 px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground',
          selected && 'rounded-md bg-accent text-chat-foreground'
        )}
      >
        <span className="flex min-w-0 flex-1 items-center gap-2">
          <ChildWorkMark state={visual} providerMark={providerMark} />
          <ChildWorkLabel child={child} inGroup={inGroup} />
        </span>
        {child.state === 'running' && child.progress && !child.stop ? (
          <span className="hidden max-w-1/3 min-w-0 truncate text-xs @xl/child:block">
            {childWorkPlainLine(child.progress)}
          </span>
        ) : null}
        <ChildWorkMeta child={child} />
        <ChevronRightMdIcon
          aria-hidden="true"
          className={cn(
            'size-3.5 shrink-0 transition motion-reduce:transition-none',
            selected
              ? 'opacity-100'
              : 'can-hover:opacity-0 can-hover:group-hover/child:opacity-100 can-hover:group-focus-visible/child:opacity-100'
          )}
        />
      </RowButton>
    </div>
  )
}

export type ChildWorkGroupItem = {
  child: ChildWorkView
  selected?: boolean
  onSelect?: () => void
  providerMark?: ReactNode
  activity?: ReactNode
  onStop?: () => void
  onOpenSession?: () => void
  defaultExpanded?: boolean
}

function groupVisualState(children: Pick<ChildWorkView, 'state'>[]): ChildWorkVisualState {
  if (children.some((child) => child.state === 'waiting')) return 'waiting'
  if (children.some((child) => child.state === 'running')) return 'running'
  if (children.some((child) => child.state === 'failed')) return 'failed'
  return 'done'
}

/**
 * Adjacent subagents launched together, under one header: "3 subagents" with 4-state counts,
 * each child a compact row on the rail below that opens in the right side panel on click.
 */
export function ChildWorkGroup({
  items,
  defaultExpanded
}: {
  items: ChildWorkGroupItem[]
  /** Open unless the group was already settled when it appeared; it never folds under the reader. */
  defaultExpanded?: boolean
}) {
  const children = items.map((item) => item.child)
  const live = children.some((child) => !childWorkSettled(child.state))
  const [openAtMount] = useState(defaultExpanded ?? live)
  const [expanded, setExpanded] = useFold(openAtMount)
  const counts = childWorkGroupCounts(children)
  const visual = groupVisualState(children)
  return (
    <div data-slot="child-work-group" className="flex flex-col">
      <DisclosureRow
        inline
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
      >
        <ChildWorkMark state={visual} />
        <span className={cn('shrink-0', live && 'text-chat-foreground')}>{childWorkGroupSummary(children)}</span>
        {counts ? <span className="min-w-0 truncate text-xs">· {counts}</span> : null}
      </DisclosureRow>
      {expanded ? (
        <div className={nestedClass}>
          {items.map((item) => (
            <ChildWorkRow
              key={item.child.id}
              child={item.child}
              selected={item.selected}
              onSelect={item.onSelect}
              providerMark={item.providerMark}
              inGroup
            />
          ))}
        </div>
      ) : null}
    </div>
  )
}

/**
 * The line that says a detached subagent ended and woke the parent into a new Turn: clicking
 * opens that subagent's detail in the right side panel.
 */
export function ChildWorkEndLine({
  child,
  selected = false,
  onSelect,
  providerMark
}: {
  child: ChildWorkView
  selected?: boolean
  onSelect?: () => void
  providerMark?: ReactNode
  activity?: ReactNode
  defaultExpanded?: boolean
}) {
  const phrase = childWorkEndPhrase(child)
  const visual = childWorkVisualState(child.state)
  return (
    <div data-slot="child-work-end-line" className="flex flex-col">
      <RowButton
        variant="quiet"
        data-current={selected || undefined}
        aria-label={childWorkWording.openDetails(child.title)}
        onClick={onSelect}
        className={cn(
          'group/child min-h-control-sm min-w-0 gap-2 px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground',
          selected && 'rounded-md bg-accent text-chat-foreground'
        )}
      >
        <ChildWorkMark state={visual} providerMark={providerMark} />
        <span className="min-w-0 flex-1 truncate">
          {childWorkKind(child)} <span className="text-chat-foreground">{child.title}</span>{' '}
          <span className={cn(visual === 'failed' && 'text-destructive')}>{phrase.verb}</span>
          {phrase.after}
        </span>
        <ChevronRightMdIcon
          aria-hidden="true"
          className={cn(
            'size-3.5 shrink-0 transition motion-reduce:transition-none',
            selected
              ? 'opacity-100'
              : 'can-hover:opacity-0 can-hover:group-hover/child:opacity-100 can-hover:group-focus-visible/child:opacity-100'
          )}
        />
      </RowButton>
    </div>
  )
}
