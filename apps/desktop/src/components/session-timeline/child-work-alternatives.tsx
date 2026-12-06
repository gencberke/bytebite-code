// Alternatives considered for the GEN-68 child entry, kept as pending fixtures for the review:
// B, a card per child; C, a line that opens the child's own conversation, as T3 Code does.
// The recommended variant is child-work-row.tsx. Delete this file if the review keeps that one.
import { ArrowLeftIcon, ChevronRightMdIcon, StopCircleIcon } from '@/components/ui/icons'
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { BlockHeader } from './block-header'
import { ChildWorkLabel, ChildWorkMark, ChildWorkMessage, ChildWorkMeta } from './child-work-row'
import type { ChildWorkView } from './child-work-view'
import {
  childWorkGroupCounts,
  childWorkGroupSummary,
  childWorkPlainLine,
  childWorkSettled,
  childWorkStateLabel,
  childWorkUnreportedNote,
  childWorkVisualState,
  childWorkWording
} from './child-work-wording'
import { DisclosureRow } from './disclosure-row'
import { useFold } from './timeline-detail'

/** One line of what the child is doing or did: progress while it runs, its result once settled. */
function childWorkDetailLine(child: ChildWorkView): string | undefined {
  const text = childWorkSettled(child.state) ? (child.failure ?? child.result) : child.progress
  return text ? childWorkPlainLine(text) : undefined
}

/**
 * B. A child as a well set into the Turn: a header with its mark, kind, title and state, then
 * what it is doing or what it found, and its work behind Show work. Several children sit side
 * by side, so parallel work reads at a glance; the cost is a block in the calm transcript.
 */
export function ChildWorkCard({
  child,
  activity,
  onStop,
  defaultShowWork = false
}: {
  child: ChildWorkView
  activity?: ReactNode
  onStop?: () => void
  defaultShowWork?: boolean
}) {
  const [showWork, setShowWork] = useState(defaultShowWork)
  const detail = childWorkDetailLine(child)
  const canStop = Boolean(onStop && child.background && !childWorkSettled(child.state))
  return (
    <section
      data-slot="child-work-card"
      aria-label={child.title}
      className={cn(
        'surface-inset flex min-w-0 flex-col',
        // A child waiting on the user takes the attention edge a pending Request has.
        // ui-check-ignore box: attention is one of the places a line is drawn (STYLEGUIDE, Surfaces)
        child.state === 'waiting' && 'border border-agent-question/50'
      )}
    >
      <BlockHeader
        icon={<ChildWorkMark state={childWorkVisualState(child.state)} />}
        actions={
          <>
            <ChildWorkMeta child={{ ...child, progress: undefined }} className="pr-2" />
            {canStop ? (
              <IconButton
                size="xs"
                side="top"
                label={childWorkWording.stop(child.title)}
                tooltip="Stop"
                onClick={onStop}
              >
                <StopCircleIcon />
              </IconButton>
            ) : null}
          </>
        }
      >
        <span className="flex min-w-0 items-center gap-1.5">
          <ChildWorkLabel child={child} />
        </span>
      </BlockHeader>
      <div className="flex flex-col gap-2 px-3 pb-2">
        {detail ? (
          <p
            className={cn(
              'line-clamp-2 text-sm',
              child.state === 'failed' ? 'text-destructive' : 'text-chat-foreground'
            )}
          >
            {detail}
          </p>
        ) : null}
        {child.unreported ? (
          <p className="text-xs text-chat-foreground-faint">{childWorkUnreportedNote(child.unreported, child.state)}</p>
        ) : null}
        {showWork && activity ? <div className="-mx-2 flex flex-col gap-1">{activity}</div> : null}
        {activity ? (
          <RowButton
            variant="quiet"
            aria-expanded={showWork}
            onClick={() => setShowWork(!showWork)}
            className="-mx-1 min-h-control-xs w-auto self-start px-1 text-xs text-chat-foreground-faint hover:text-chat-foreground"
          >
            {showWork ? childWorkWording.hideWork : childWorkWording.showWork}
          </RowButton>
        ) : null}
      </div>
    </section>
  )
}

/** B, several children: two wells to a row. */
export function ChildWorkCards({
  items
}: {
  items: { child: ChildWorkView; activity?: ReactNode; onStop?: () => void }[]
}) {
  return (
    <div data-slot="child-work-cards" className={cn('grid gap-2', items.length > 1 && 'grid-cols-2')}>
      {items.map((item) => (
        <ChildWorkCard key={item.child.id} child={item.child} activity={item.activity} onStop={item.onStop} />
      ))}
    </div>
  )
}

/**
 * C. A child as a two-line link in the parent's Turn, after T3 Code: mark, title, one muted line
 * of progress or result, its state and time, and a chevron. Activating it opens the child's own
 * read-only conversation in place of the parent's.
 */
export function ChildWorkLink({
  child,
  onOpen,
  inGroup = false
}: {
  child: ChildWorkView
  onOpen: () => void
  inGroup?: boolean
}) {
  const detail = childWorkDetailLine(child)
  return (
    <RowButton
      variant="quiet"
      data-slot="child-work-link"
      aria-label={childWorkWording.open(child.title)}
      aria-description={childWorkStateLabel(child)}
      onClick={onOpen}
      className="group/link min-h-control-md items-center gap-2 px-1 py-1 text-sm text-chat-foreground-faint hover:text-chat-foreground"
    >
      <span className="flex size-4 shrink-0 items-center justify-center">
        <ChildWorkMark state={childWorkVisualState(child.state)} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex min-w-0 items-center gap-2">
          <ChildWorkLabel child={child} inGroup={inGroup} />
        </span>
        {detail ? (
          <span className={cn('truncate text-xs', child.state === 'failed' && 'text-destructive')}>{detail}</span>
        ) : null}
      </span>
      <ChildWorkMeta child={{ ...child, progress: undefined }} />
      <ChevronRightMdIcon aria-hidden="true" className="size-3.5 shrink-0" />
    </RowButton>
  )
}

/** C, several children: the header folds them as T3 Code's "3 subagents" does. */
export function ChildWorkLinkGroup({
  members: children,
  onOpen,
  defaultExpanded
}: {
  members: ChildWorkView[]
  onOpen: (id: string) => void
  defaultExpanded?: boolean
}) {
  const live = children.some((child) => !childWorkSettled(child.state))
  const [expanded, setExpanded] = useFold(defaultExpanded ?? live)
  const counts = childWorkGroupCounts(children)
  return (
    <div data-slot="child-work-link-group" className="flex flex-col">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)}>
        <span className={cn('truncate', live && 'text-chat-foreground')}>{childWorkGroupSummary(children)}</span>
        {counts ? <span className="shrink-0 text-xs">· {counts}</span> : null}
      </DisclosureRow>
      {expanded ? (
        <div className="ml-3 flex flex-col border-l border-chat-code-border pl-3">
          {children.map((child) => (
            <ChildWorkLink key={child.id} child={child} onOpen={() => onOpen(child.id)} inGroup />
          ))}
        </div>
      ) : null}
    </div>
  )
}

/**
 * C, the child's own conversation: the bar over it names the child, says it runs on its own
 * (it takes no messages) and leads back to the parent; its brief, work and reply follow.
 */
export function ChildWorkConversation({
  child,
  parentTitle,
  onBack,
  children
}: {
  child: ChildWorkView
  parentTitle: string
  onBack: () => void
  children: ReactNode
}) {
  return (
    <section data-slot="child-work-conversation" aria-label={child.title} className="flex flex-col gap-6">
      <header className="flex min-h-control-md min-w-0 items-center gap-2 text-sm">
        <Button variant="ghost" size="sm" onClick={onBack} className="-ml-2 text-chat-foreground-faint">
          <ArrowLeftIcon />
          {childWorkWording.backToParent(parentTitle)}
        </Button>
        <span className="flex min-w-0 flex-1 items-center gap-2 text-chat-foreground-faint">
          <span className="flex size-4 shrink-0 items-center justify-center">
            <ChildWorkMark state={childWorkVisualState(child.state)} />
          </span>
          <ChildWorkLabel child={child} />
        </span>
        <span className="shrink-0 text-xs text-chat-foreground-faint">{childWorkWording.runsOnItsOwn}</span>
        <ChildWorkMeta child={{ ...child, progress: undefined }} className="text-chat-foreground-faint" />
      </header>
      {children}
      {child.unreported ? (
        <p className="text-xs text-chat-foreground-faint">{childWorkUnreportedNote(child.unreported, child.state)}</p>
      ) : null}
      {child.result && childWorkSettled(child.state) ? <ChildWorkMessage text={child.result} /> : null}
    </section>
  )
}
