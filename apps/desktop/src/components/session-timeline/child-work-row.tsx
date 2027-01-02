import { ChevronRightMdIcon, RobotIcon } from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { RowButton } from '@/components/ui/row-button'
import { ActivityMark } from '@/components/ui/activity-mark'
import { cn } from '@/lib/class-names'
import { ChatMarkdown } from './chat-markdown'
import type { ChildWorkView } from './child-work-view'
import {
  childWorkAskedPhrase,
  childWorkEndPhrase,
  childWorkGroupCounts,
  childWorkGroupSummary,
  childWorkKind,
  childWorkOutcomeNote,
  childWorkPlainLine,
  childWorkReportedPhrase,
  childWorkSettled,
  childWorkShowsElapsed,
  childWorkStateLabel,
  childWorkUnreportedNote,
  childWorkBadge,
  childWorkVisualState,
  childWorkWording,
  type ChildWorkAsk,
  type ChildWorkBadge,
  type ChildWorkReportDelivery
} from './child-work-wording'
import { DisclosureRow } from './disclosure-row'
import { useRememberedFold } from './fold-memory'

/** The rail that marks nesting, as under a tool run's header (STYLEGUIDE, Surfaces). */
const nestedClass = 'ml-3 flex flex-col border-l border-chat-code-border pl-3'

/**
 * A subagent's line stands a step taller than a transcript line (owner, 2026-12-09), so a child
 * reads apart from the tool calls around it and is an easier target.
 */
const lineClass = 'min-h-control-md'

/** The most marks a group's header stacks: one per child, up to five (owner, 2026-12-09). */
export const STACKED_MARKS = 5

/** Groups up to this size start open; a wider fan-out starts folded, so the reply stays near. */
const OPEN_GROUP = 3

/**
 * The leading subagent icon (GEN-308): the provider's harness mark (RobotIcon where
 * there is none) with a small state badge at its bottom-right corner, cut out of the mark so it
 * reads on any surface. Completed is green; a child that stopped, ended unreported or was lost
 * has a neutral ring (owner, 2026-12-06).
 */
export function ChildWorkMark({
  state,
  providerMark,
  className
}: {
  state?: ChildWorkBadge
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
      <span className={cn('flex size-4 items-center justify-center', state && 'badge-cutout')}>
        {providerMark ?? <RobotIcon aria-hidden="true" className="size-3.5 shrink-0" />}
      </span>
      {state ? (
        <ActivityMark
          state={state === 'neutral' ? 'pending' : state === 'running' ? 'working' : state}
          className="absolute -right-0.5 -bottom-0.5 size-2.5"
        />
      ) : null}
    </span>
  )
}

function ChildWorkStateText({ child }: { child: ChildWorkView }) {
  const visual = childWorkVisualState(child.state)
  return (
    <span
      data-slot="child-work-state"
      data-state={visual}
      className={cn(
        'max-w-full shrink-0',
        visual === 'waiting' && !child.stop && 'text-agent-question-text pulse-once',
        visual === 'failed' && 'text-destructive'
      )}
    >
      {childWorkStateLabel(child)}
    </span>
  )
}

/**
 * Quiet meta at the row's end: state label (4 states: running, awaiting approval/answer, done,
 * failed), then elapsed duration when meaningful. A running child's ticking clock comes in as
 * `elapsed`, so only that label renders each second.
 */
export function ChildWorkMeta({
  child,
  elapsed,
  className
}: {
  child: ChildWorkView
  elapsed?: ReactNode
  className?: string
}) {
  return (
    <span
      className={cn(
        'flex max-w-1/2 shrink-0 flex-wrap items-center justify-end gap-x-2 text-right text-xs tabular-nums',
        className
      )}
    >
      <ChildWorkStateText child={child} />
      {childWorkShowsElapsed(child.state) && (elapsed ?? child.elapsedLabel) ? (
        <span>{elapsed ?? child.elapsedLabel}</span>
      ) : null}
    </span>
  )
}

/** The child's own text uses the same reading size as a chat reply. */
export function ChildWorkMessage({ text }: { text: string }) {
  return <ChatMarkdown text={text} className="px-1 text-reading text-chat-foreground" />
}

/** The brief, folded to three lines with a fade when longer, and a control to read all of it. */
export function ChildWorkBrief({ text }: { text: string }) {
  const bodyRef = useRef<HTMLDivElement>(null)
  const [overflows, setOverflows] = useState(false)
  const [unfolded, setUnfolded] = useState(false)
  // Measured only while folded, where the height cut applies: unfolded, the body never overflows,
  // and "Show less" must stay. A width change while folded measures again.
  useLayoutEffect(() => {
    const body = bodyRef.current
    if (!body || unfolded) return
    const measure = () => setOverflows(body.scrollHeight > body.clientHeight + 1)
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(body)
    return () => observer.disconnect()
  }, [text, unfolded])
  const folded = overflows && !unfolded
  return (
    <div className="flex flex-col items-start">
      {/* Cut by height, not by line clamp, so a list or code block fades out instead of breaking mid-block. */}
      <div ref={bodyRef} className={cn('w-full', !unfolded && 'max-h-16 overflow-hidden', folded && 'mask-b-from-60%')}>
        <ChatMarkdown text={text} className="px-1 text-sm text-chat-foreground" />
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
 * given, its result or failure, its own work, any outcome/unreported note, and its token usage.
 */
export function ChildWorkDetails({
  child,
  activity,
  conversation = false
}: {
  child: ChildWorkView
  /** The child's own Items, composed from the timeline's composites. */
  activity?: ReactNode
  /** The activity includes the full prompts and replies in reading order. */
  conversation?: boolean
}) {
  const content = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const body = content.current
    const scroll = body?.closest<HTMLElement>('[data-history-scroll]')
    if (!conversation || !body || !scroll) return
    let following = true
    const track = () => {
      following = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight <= 2
    }
    const follow = () => {
      if (following) scroll.scrollTop = scroll.scrollHeight
    }
    follow()
    const observer = new ResizeObserver(follow)
    observer.observe(body)
    scroll.addEventListener('scroll', track)
    return () => {
      observer.disconnect()
      scroll.removeEventListener('scroll', track)
    }
  }, [conversation])
  const outcomeNote = childWorkOutcomeNote(child)
  return (
    <div ref={content} className="flex flex-col gap-4">
      {!conversation && child.brief ? (
        <section className="surface-inset flex flex-col gap-1 px-2 py-2">
          <h4 className="px-1 text-xs font-medium text-muted-foreground">{childWorkWording.briefHeading}</h4>
          <ChildWorkBrief text={child.brief} />
        </section>
      ) : null}
      {!conversation && child.result && childWorkSettled(child.state) ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-label text-foreground">{childWorkWording.resultHeading}</h4>
          <ChildWorkMessage text={child.result} />
        </section>
      ) : null}
      {child.failure ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-label text-destructive">{childWorkWording.failureHeading}</h4>
          <p className="px-1 text-reading whitespace-pre-wrap wrap-anywhere text-chat-foreground">{child.failure}</p>
        </section>
      ) : null}
      {activity ? (
        <section className="flex flex-col gap-1">
          <h4 className="px-1 text-xs font-medium text-muted-foreground">{childWorkWording.workHeading}</h4>
          <div className={conversation ? 'flex flex-col gap-3' : 'flex flex-col gap-1'}>{activity}</div>
        </section>
      ) : null}
      {outcomeNote ? <p className="px-1 text-xs text-muted-foreground">{outcomeNote}</p> : null}
      {child.unreported ? (
        <p className="px-1 text-xs text-muted-foreground">{childWorkUnreportedNote(child.unreported, child.state)}</p>
      ) : null}
      {child.tokensLabel ? (
        <p className="truncate px-1 text-xs text-muted-foreground tabular-nums">{child.tokensLabel}</p>
      ) : null}
    </div>
  )
}

/** In the chat a child reads the same whether or not its provider runs it in the background. */
const lineBadge = (child: ChildWorkView) => childWorkBadge({ ...child, background: false })

/**
 * One task on one line, which opens its full activity in the side panel: what it does while it
 * runs, then how it ended and how long it took (owner, 2027-01-02). Its words change; its height
 * does not.
 */
export function ChildWorkRow({
  child,
  selected = false,
  onSelect,
  providerMark
}: {
  child: ChildWorkView
  /** True when this subagent is currently open in the right side panel. */
  selected?: boolean
  /** Opens or focuses this subagent's detail tab in the right side panel. */
  onSelect?: () => void
  /** The provider's harness mark the state badge sits on. */
  providerMark?: ReactNode
}) {
  const kind = childWorkKind(child)
  // The badge already says it runs, so the line says what it does. A stop on its way, and a child
  // that has reported nothing yet, keep the state word.
  const activity =
    child.state === 'running' && !child.stop && child.activity ? childWorkPlainLine(child.activity) : undefined
  return (
    <div data-slot="child-work-row" data-child-id={child.id} className="flex flex-col">
      <RowButton
        variant="quiet"
        data-current={selected || undefined}
        onClick={onSelect}
        className={cn(
          'group/child h-control-md min-w-0 gap-2 px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground',
          selected && 'rounded-md bg-accent text-chat-foreground'
        )}
      >
        <ChildWorkMark state={lineBadge(child)} providerMark={providerMark} />
        {kind ? (
          <span className="max-w-1/3 shrink-0 truncate" title={kind}>
            {kind}
          </span>
        ) : null}
        <span title={child.title} className="min-w-0 truncate text-chat-foreground">
          {child.title}
        </span>
        {activity ? (
          // Takes only the room that is left, so a new step never moves the title.
          <span
            data-slot="child-work-activity"
            title={activity}
            className="min-w-16 flex-1 basis-0 truncate text-left text-xs"
          >
            {activity}
          </span>
        ) : (
          <span className="flex shrink-0 items-center gap-2 text-xs tabular-nums">
            <ChildWorkStateText child={child} />
            {childWorkSettled(child.state) && childWorkShowsElapsed(child.state) && child.elapsedLabel ? (
              <span>{child.elapsedLabel}</span>
            ) : null}
          </span>
        )}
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
}

/** The stacked marks carry one badge, for the state a reader acts on first. */
export function childWorkGroupBadge(children: ChildWorkView[]): ChildWorkBadge {
  const states = children.map(lineBadge)
  const order = ['needs-approval', 'needs-answer', 'running', 'failed', 'neutral', 'done'] as const
  return order.find((state) => states.includes(state)) ?? 'neutral'
}

/**
 * A group's header mark (owner, 2026-12-09): one harness mark per child, up to five, the first
 * child's in front with the group's state badge and each next one behind it, only its left edge
 * showing, so the header says how many ran and on which providers.
 */
export function ChildWorkStack({ marks, state }: { marks: ReactNode[]; state: ChildWorkBadge }) {
  const [front, ...behind] = marks.slice(0, STACKED_MARKS)
  return (
    <span data-slot="child-work-stack" data-count={behind.length + 1} className="flex shrink-0 items-center">
      {[...behind].reverse().map((mark, index) => (
        <span
          key={index}
          aria-hidden="true"
          className="stack-cutout -mr-2 flex size-4 shrink-0 items-center justify-center"
        >
          {mark ?? <RobotIcon className="size-3.5 shrink-0" />}
        </span>
      ))}
      <ChildWorkMark state={state} providerMark={front} />
    </span>
  )
}

/**
 * Adjacent subagents launched together, under one header: "3 subagents" with what is open or
 * needs a look, each child a line on the rail below. It folds and opens only when the reader
 * asks, never because a child or the Turn ended.
 */
export function ChildWorkGroup({
  items,
  defaultExpanded
}: {
  items: ChildWorkGroupItem[]
  /** Until the user folds or opens it. By its size when it appeared, unless a caller sets it. */
  defaultExpanded?: boolean
}) {
  const children = items.map((item) => item.child)
  const live = children.some((child) => !childWorkSettled(child.state))
  const [openAtMount] = useState(defaultExpanded ?? items.length <= OPEN_GROUP)
  const [expanded, setExpanded] = useRememberedFold(
    children.map((child) => child.id),
    openAtMount
  )
  const counts = childWorkGroupCounts(children)
  const badge = childWorkGroupBadge(children)
  return (
    <div data-slot="child-work-group" className="flex flex-col">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)} className={lineClass}>
        <ChildWorkStack marks={items.map((item) => item.providerMark)} state={badge} />
        <span className={cn('shrink-0', live && 'text-chat-foreground')}>{childWorkGroupSummary(children)}</span>
        {counts ? <span className="min-w-0 text-xs text-pretty">· {counts}</span> : null}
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
  asked,
  reported,
  reportDelivery,
  selected = false,
  onSelect,
  providerMark
}: {
  child: ChildWorkView
  /**
   * The line opens a Turn the child's Request notice started (GEN-69): it says what the child
   * asked, in the past, with no state on its mark, since the Request may long be answered.
   */
  asked?: ChildWorkAsk
  /**
   * The line stands for a message the child sent its parent's agent on the way (GEN-69, D-79;
   * the owner's choice C of 2026-12-08): its words follow the title on the same line, cut where
   * the line ends, with no state on its mark. The child's own history holds the whole of it.
   */
  reported?: string
  /** That message did not reach the agent, or may not have. */
  reportDelivery?: ChildWorkReportDelivery
  selected?: boolean
  onSelect?: () => void
  providerMark?: ReactNode
}) {
  const inline = reported !== undefined
  const neutral = !!asked || inline
  const phrase = inline
    ? { verb: childWorkReportedPhrase(reportDelivery), after: `: ${childWorkPlainLine(reported)}` }
    : asked
      ? { verb: childWorkAskedPhrase(asked), after: '' }
      : childWorkEndPhrase(child)
  const visual = neutral ? undefined : childWorkVisualState(child.state)
  const kind = childWorkKind(child)
  // A report's words take the room that is left; the title keeps its own.
  return (
    <div data-slot="child-work-end-line" className="flex flex-col">
      <RowButton
        variant="quiet"
        data-current={selected || undefined}
        onClick={onSelect}
        className={cn(
          'group/child min-w-0 gap-2 px-1 py-1.5 text-sm text-chat-foreground-faint hover:text-chat-foreground',
          lineClass,
          selected && 'rounded-md bg-accent text-chat-foreground'
        )}
      >
        <ChildWorkMark state={neutral ? undefined : childWorkBadge(child)} providerMark={providerMark} />
        {/* A long title truncates; how the child ended stays in sight. */}
        <span className="flex min-w-0 flex-1 items-baseline">
          {kind ? <span className="shrink-0 whitespace-pre">{`${kind} `}</span> : null}
          <span className={cn('truncate text-chat-foreground', inline ? 'max-w-1/2 shrink-0' : 'min-w-0')}>
            {child.title}
          </span>
          <span className={cn('whitespace-pre', inline ? 'min-w-0 truncate' : 'shrink-0')}>
            {' '}
            <span className={cn(visual === 'failed' && 'text-destructive')}>{phrase.verb}</span>
            {phrase.after}
          </span>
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
