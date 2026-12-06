import { ArrowCurvedRightIcon, RobotIcon, ShieldKeyIcon, StopCircleIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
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
 * child is one), the request's shield while it waits on the user, then its kind once settled.
 */
export function ChildWorkMark({ child }: { child: Pick<ChildWorkView, 'state'> }) {
  if (child.state === 'running') return <BackgroundTaskMark />
  if (child.state === 'waiting') return <ShieldKeyIcon aria-hidden="true" className="size-3.5 text-agent-question" />
  return <RobotIcon aria-hidden="true" className={cn('size-3.5', child.state === 'failed' && 'text-destructive/70')} />
}

/** Quiet meta at the row's end: the state word, then the time. */
export function ChildWorkMeta({ child, className }: { child: ChildWorkView; className?: string }) {
  // While it runs, the progress before the meta already says what it is doing.
  const label = child.state === 'running' && child.progress ? null : childWorkStateLabel(child)
  return (
    <span className={cn('flex shrink-0 items-center gap-2 text-xs tabular-nums', className)}>
      {label ? (
        <span
          className={cn(
            child.state === 'waiting' && 'text-agent-question',
            child.state === 'failed' && 'text-destructive'
          )}
        >
          {label}
        </span>
      ) : null}
      {child.elapsedLabel && childWorkShowsElapsed(child.state) ? <span>{child.elapsedLabel}</span> : null}
    </span>
  )
}

/** The muted kind, the provider's mark for a child on another provider, then the title. */
export function ChildWorkLabel({ child, inGroup = false }: { child: ChildWorkView; inGroup?: boolean }) {
  // Under a group's "Running 3 subagents" a child names its kind only when the provider gave one.
  const kind = inGroup && !child.role ? null : childWorkKind(child)
  return (
    <>
      {kind ? <span className="shrink-0">{kind}</span> : null}
      {child.provider ? <ProviderMark provider={child.provider} className="text-chat-foreground" /> : null}
      <span className="min-w-0 truncate text-chat-foreground">{child.title}</span>
    </>
  )
}

/** The child's own text, at the reading size of activity rather than of a reply. */
export function ChildWorkMessage({ text }: { text: string }) {
  return <ChatMarkdown text={text} className="px-1 text-sm text-chat-foreground" />
}

/**
 * What a child did, opened under its line: the brief it was given, its own work, its result or
 * why it failed, what its provider cannot report, and its model and usage when reported.
 */
export function ChildWorkDetails({
  child,
  activity,
  onOpenSession
}: {
  child: ChildWorkView
  /** The child's own Items, composed from the timeline's composites. */
  activity?: ReactNode
  /** A delegated child is a Session of its own (GEN-69). */
  onOpenSession?: () => void
}) {
  return (
    <div className="flex flex-col gap-2">
      {child.brief ? (
        <ChatMarkdown text={child.brief} className="line-clamp-3 px-1 text-sm text-chat-foreground-faint" />
      ) : null}
      {activity ? <div className="flex flex-col gap-1">{activity}</div> : null}
      {child.result && childWorkSettled(child.state) ? <ChildWorkMessage text={child.result} /> : null}
      {child.failure ? <p className="px-1 text-sm whitespace-pre-wrap text-destructive">{child.failure}</p> : null}
      {child.unreported ? (
        <p className="px-1 text-xs text-chat-foreground-faint">{childWorkUnreportedNote(child.unreported)}</p>
      ) : null}
      {child.usageLabel || onOpenSession ? (
        <div className="flex min-h-control-xs items-center gap-2 px-1 text-xs text-chat-foreground-faint">
          {child.usageLabel ? <span className="min-w-0 truncate tabular-nums">{child.usageLabel}</span> : null}
          {onOpenSession ? (
            <Button variant="ghost" size="xs" onClick={onOpenSession} className="-ml-1">
              <ArrowCurvedRightIcon />
              {childWorkWording.openSession}
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

/**
 * One child in the parent's Turn, where it was launched (docs/specs/provider-subagents.md): a
 * line of the conversation with its mark, kind and title, its latest progress while it runs, and
 * its state and time. It opens in place, on a rail, to what the child did. A child that outlived
 * its Turn is a background task: Stop takes the meta's place on hover and keyboard focus.
 */
export function ChildWorkRow({
  child,
  activity,
  onStop,
  onOpenSession,
  inGroup = false,
  defaultExpanded = false
}: {
  child: ChildWorkView
  activity?: ReactNode
  onStop?: () => void
  onOpenSession?: () => void
  /** A line under a group's header. */
  inGroup?: boolean
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const live = !childWorkSettled(child.state)
  const canStop = Boolean(onStop && child.background && live)
  const swap = canStop
    ? 'can-hover:group-hover/child:invisible can-hover:group-has-[:focus-visible]/child:invisible'
    : undefined
  return (
    <div data-slot="child-work-row" data-child-id={child.id} className="flex flex-col">
      <div className="group/child relative flex min-w-0 items-center">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={<ChildWorkMark child={child} />}
          trailing={
            <>
              {child.state === 'running' && child.progress ? (
                <span className="min-w-0 max-w-xs truncate text-xs">{childWorkPlainLine(child.progress)}</span>
              ) : null}
              <ChildWorkMeta child={child} className={swap} />
            </>
          }
          className="min-w-0 flex-1"
        >
          <ChildWorkLabel child={child} inGroup={inGroup} />
        </DisclosureRow>
        {canStop ? (
          <IconButton
            size="xs"
            side="top"
            label={childWorkWording.stop(child.title)}
            tooltip="Stop"
            onClick={onStop}
            className="text-chat-foreground-faint can-hover:absolute can-hover:right-6 can-hover:opacity-0 can-hover:group-hover/child:opacity-100 can-hover:group-has-[:focus-visible]/child:opacity-100"
          >
            <StopCircleIcon />
          </IconButton>
        ) : null}
      </div>
      {expanded ? (
        <div className={cn(nestedClass, 'mt-1 mb-2')}>
          <ChildWorkDetails child={child} activity={activity} onOpenSession={onOpenSession} />
        </div>
      ) : null}
    </div>
  )
}

/**
 * Adjacent children launched together, under one header as a tool run's calls are: "Running 3
 * subagents" with the counts a reader acts on, each child its own line on the rail below.
 */
export function ChildWorkGroup({
  items,
  defaultExpanded
}: {
  items: { child: ChildWorkView; activity?: ReactNode; onStop?: () => void; onOpenSession?: () => void }[]
  /** Open while any child runs, folded once all settled, unless the screen says otherwise. */
  defaultExpanded?: boolean
}) {
  const children = items.map((item) => item.child)
  const live = children.some((child) => !childWorkSettled(child.state))
  const [expanded, setExpanded] = useFold(defaultExpanded ?? live)
  const counts = childWorkGroupCounts(children)
  const waiting = children.some((child) => child.state === 'waiting')
  const failed = children.some((child) => child.state === 'failed')
  const icon = waiting ? (
    <ShieldKeyIcon aria-hidden="true" className="size-3.5 text-agent-question" />
  ) : live ? (
    <BackgroundTaskMark />
  ) : (
    <RobotIcon aria-hidden="true" className={cn('size-3.5', failed && 'text-destructive/70')} />
  )
  return (
    <div data-slot="child-work-group" className="flex flex-col">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)} icon={icon}>
        <span className={cn('truncate', live && 'text-chat-foreground')}>{childWorkGroupSummary(children)}</span>
        {counts ? <span className="shrink-0 text-xs">· {counts}</span> : null}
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
 * message would be, and opens to what the child reported.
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
  return (
    <div data-slot="child-work-end-line" className="flex flex-col">
      <DisclosureRow expanded={expanded} onToggle={() => setExpanded(!expanded)} icon={<ChildWorkMark child={child} />}>
        <span className="min-w-0 truncate">
          <span className="text-chat-foreground">{child.title}</span>{' '}
          <span className={cn(child.state === 'failed' && 'text-destructive')}>{childWorkEndPhrase(child)}</span>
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
