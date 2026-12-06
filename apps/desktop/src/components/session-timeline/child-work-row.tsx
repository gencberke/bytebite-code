import {
  ArrowCurvedRightIcon,
  ChatTripleDotsIcon,
  FollowupIcon,
  RobotIcon,
  ShieldKeyIcon,
  StopCircleIcon
} from '@/components/ui/icons'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import { BackgroundTaskMark } from './background-task-row'
import { ChatMarkdown } from './chat-markdown'
import type { ChildWorkView } from './child-work-view'
import {
  childWorkEndPhrase,
  childWorkGroupCounts,
  childWorkGroupSummary,
  childWorkKind,
  childWorkLostNote,
  childWorkPlainLine,
  childWorkSettled,
  childWorkShowsElapsed,
  childWorkStateLabel,
  childWorkUnreportedNote,
  childWorkWording
} from './child-work-wording'
import { DisclosureRow } from './disclosure-row'
import { useFold } from './timeline-detail'

/** The rail that marks nesting, as under a tool run's header (STYLEGUIDE, Surfaces). */
const nestedClass = 'ml-3 flex flex-col border-l border-chat-code-border pl-3'

/**
 * The leading mark: the working ring while the child runs, as a background task's (a background
 * child is one); while it waits on the user, the mark its Request has (the shield for an
 * approval, the question for an answer); its kind once settled.
 */
export function ChildWorkMark({ child }: { child: Pick<ChildWorkView, 'state' | 'waitingFor'> }) {
  if (child.state === 'running') return <BackgroundTaskMark />
  if (child.state === 'waiting') {
    const Icon = child.waitingFor === 'answer' ? ChatTripleDotsIcon : ShieldKeyIcon
    return <Icon aria-hidden="true" className="size-3.5 text-agent-question" />
  }
  return <RobotIcon aria-hidden="true" className={cn('size-3.5', child.state === 'failed' && 'text-destructive/70')} />
}

/**
 * Quiet meta at the row's end: the state word, always, then the time. A waiting child's word
 * takes the question's text step and pulses once when it arrives, as a waiting Request's label.
 */
export function ChildWorkMeta({ child, className }: { child: ChildWorkView; className?: string }) {
  return (
    <span className={cn('flex shrink-0 items-center gap-2 text-xs tabular-nums', className)}>
      <span
        data-slot="child-work-state"
        className={cn(
          child.state === 'waiting' && !child.stop && 'text-agent-question-text pulse-once',
          child.state === 'failed' && 'text-destructive'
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
 * another provider ends with that provider's mark in the faint step, as the sidebar's harness mark.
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
  // Under a group's "3 subagents" a child names its kind only when the provider gave one.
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
function ChildWorkBrief({ text }: { text: string }) {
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
 * What a child did, opened under its line: the brief it was given, its own work, its result or
 * why it failed, what its provider cannot report or why its end is unknown, and its model and
 * usage when reported.
 */
export function ChildWorkDetails({
  child,
  activity
}: {
  child: ChildWorkView
  /** The child's own Items, composed from the timeline's composites. */
  activity?: ReactNode
}) {
  return (
    <div className="flex flex-col gap-2">
      {child.brief ? <ChildWorkBrief text={child.brief} /> : null}
      {activity ? <div className="flex flex-col gap-1">{activity}</div> : null}
      {child.result && childWorkSettled(child.state) ? <ChildWorkMessage text={child.result} /> : null}
      {child.failure ? <p className="px-1 text-sm whitespace-pre-wrap text-destructive">{child.failure}</p> : null}
      {child.unreported ? (
        <p className="px-1 text-xs text-chat-foreground-faint">
          {childWorkUnreportedNote(child.unreported, child.state)}
        </p>
      ) : null}
      {child.state === 'unknown' && child.lostAt ? (
        <p className="px-1 text-xs text-chat-foreground-faint">{childWorkLostNote(child.lostAt)}</p>
      ) : null}
      {child.usageLabel ? (
        <p className="truncate px-1 text-xs text-chat-foreground-faint tabular-nums">{child.usageLabel}</p>
      ) : null}
    </div>
  )
}

/**
 * One child in the parent's Turn, where it was launched (docs/specs/provider-subagents.md): a
 * line of the conversation with its mark, kind and title, its latest progress while it runs
 * when there is room, and its state and time. It opens in place, on a rail, to what the child
 * did. A child that outlived its Turn is a background task: Stop takes the meta's place on hover
 * and keyboard focus, and so does Open for a delegated child, which has a Session of its own.
 */
export function ChildWorkRow({
  child,
  activity,
  onStop,
  onOpenSession,
  providerMark,
  inGroup = false,
  defaultExpanded = false
}: {
  child: ChildWorkView
  activity?: ReactNode
  onStop?: () => void
  /** A delegated child is a Session of its own (GEN-69). */
  onOpenSession?: () => void
  /** A delegated child on another provider shows that provider's mark after its title. */
  providerMark?: ReactNode
  /** A line under a group's header. */
  inGroup?: boolean
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const live = !childWorkSettled(child.state)
  // A stop on its way leaves nothing to press until it is confirmed or it is overdue.
  const canStop = Boolean(onStop && child.background && live && child.stop !== 'sent')
  const hasActions = canStop || Boolean(onOpenSession)
  const swap = hasActions
    ? 'can-hover:group-hover/child:invisible can-hover:group-has-[:focus-visible]/child:invisible'
    : undefined
  return (
    <div data-slot="child-work-row" data-child-id={child.id} className="@container/child flex flex-col">
      <div className="group/child relative flex min-w-0 items-center">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={<ChildWorkMark child={child} />}
          trailing={
            <>
              {child.state === 'running' && child.progress && !child.stop ? (
                // Only where the column has room, and never more than a third of the line: the title wins.
                <span className="hidden max-w-1/3 min-w-0 truncate text-xs @xl/child:block">
                  {childWorkPlainLine(child.progress)}
                </span>
              ) : null}
              <ChildWorkMeta child={child} className={swap} />
            </>
          }
          className="min-w-0 flex-1"
        >
          <ChildWorkLabel child={child} inGroup={inGroup} providerMark={providerMark} />
        </DisclosureRow>
        {hasActions ? (
          <span className="flex shrink-0 items-center can-hover:absolute can-hover:right-6 can-hover:opacity-0 can-hover:group-hover/child:opacity-100 can-hover:group-has-[:focus-visible]/child:opacity-100">
            {onOpenSession ? (
              <IconButton
                size="xs"
                side="top"
                label={childWorkWording.openSession(child.title)}
                tooltip="Open Session"
                onClick={onOpenSession}
                className="text-chat-foreground-faint"
              >
                <ArrowCurvedRightIcon />
              </IconButton>
            ) : null}
            {canStop ? (
              <IconButton
                size="xs"
                side="top"
                label={
                  child.stop === 'unconfirmed'
                    ? childWorkWording.stopAgain(child.title)
                    : childWorkWording.stop(child.title)
                }
                tooltip={child.stop === 'unconfirmed' ? 'Stop again' : 'Stop'}
                onClick={onStop}
                className="text-chat-foreground-faint"
              >
                <StopCircleIcon />
              </IconButton>
            ) : null}
          </span>
        ) : null}
      </div>
      {expanded ? (
        <div className={cn(nestedClass, 'mt-1 mb-2')}>
          <ChildWorkDetails child={child} activity={activity} />
        </div>
      ) : null}
    </div>
  )
}

export type ChildWorkGroupItem = {
  child: ChildWorkView
  activity?: ReactNode
  onStop?: () => void
  onOpenSession?: () => void
  defaultExpanded?: boolean
}

/**
 * Adjacent children launched together, under one header as a tool run's calls are: "3
 * subagents" with the counts a reader acts on, each child its own line on the rail below.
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
  const waiting = children.find((child) => child.state === 'waiting')
  const failed = children.some((child) => child.state === 'failed')
  const icon = waiting ? (
    <ChildWorkMark child={waiting} />
  ) : live ? (
    <BackgroundTaskMark />
  ) : (
    <RobotIcon aria-hidden="true" className={cn('size-3.5', failed && 'text-destructive/70')} />
  )
  return (
    <div data-slot="child-work-group" className="flex flex-col">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)} icon={icon}>
        <span className={cn('shrink-0', live && 'text-chat-foreground')}>{childWorkGroupSummary(children)}</span>
        {counts ? <span className="min-w-0 truncate text-xs">· {counts}</span> : null}
      </DisclosureRow>
      {expanded ? (
        <div className={nestedClass}>
          {items.map((item) => (
            <ChildWorkRow
              key={item.child.id}
              child={item.child}
              activity={item.activity}
              onStop={item.onStop}
              onOpenSession={item.onOpenSession}
              defaultExpanded={item.defaultExpanded}
              inGroup
            />
          ))}
        </div>
      ) : null}
    </div>
  )
}

/**
 * The line that says a background child ended: "Explore Find the reader's error path finished
 * after 4m 2s". It stands first in the Turn the provider began because of it, where the user's
 * message would be, and opens to what the child reported. Only the word "failed" takes the
 * destructive step.
 */
export function ChildWorkEndLine({
  child,
  activity,
  defaultExpanded = false
}: {
  child: ChildWorkView
  activity?: ReactNode
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const phrase = childWorkEndPhrase(child)
  return (
    <div data-slot="child-work-end-line" className="flex flex-col">
      <DisclosureRow expanded={expanded} onToggle={() => setExpanded(!expanded)} icon={<ChildWorkMark child={child} />}>
        <span className="min-w-0 truncate">
          {childWorkKind(child)} <span className="text-chat-foreground">{child.title}</span>{' '}
          <span className={cn(child.state === 'failed' && 'text-destructive')}>{phrase.verb}</span>
          {phrase.after}
        </span>
      </DisclosureRow>
      {expanded ? (
        <div className={cn(nestedClass, 'mt-1 mb-2')}>
          <ChildWorkDetails child={child} activity={activity} />
        </div>
      ) : null}
    </div>
  )
}
