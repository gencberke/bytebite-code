// Pending (GEN-67): the timeline's parts of a Session fork, in the variants the owner compares
// (docs/specs/session-fork.md, "What is visible"). Nothing here is wired to the engine yet.
import { useState, type ReactNode } from 'react'
import { BranchAltIcon, DotsHorizontalIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { DisclosureRow } from './disclosure-row'
import { PlainNotice } from './notice-row'
import type { CarriedForkView, ForkMarkerView, ForkReplyActionView } from './session-fork-view'
import {
  carriedForkLine,
  forkMarkerBoundary,
  forkMarkerDeleted,
  forkMarkerLead,
  forkReplyBusyLabel,
  forkReplyLabel,
  inheritedFoldLabel
} from './session-fork-wording'

/**
 * Shown on a pointer only while the reply is hovered or holds focus, like a sent message's Copy.
 * It stays in the tab order, so focus reveals it; busy or `revealed` keeps it showing.
 */
const revealOnReply =
  'transition-opacity motion-reduce:transition-none can-hover:opacity-0 can-hover:group-hover/reply:opacity-100 can-hover:group-focus-within/reply:opacity-100'

type ForkReplyActionProps = {
  view: ForkReplyActionView
  onFork: () => void
  /** Fixtures only: draw the hovered state without a pointer. */
  revealed?: boolean
}

/**
 * Variant A: Fork from this response as its own quiet icon after the reply's Copy and time. Busy swaps the
 * icon for the wait mark and names the wait; the button keeps focus and ignores further clicks.
 */
export function ForkReplyAction({ view, onFork, revealed }: ForkReplyActionProps) {
  const busy = view.state === 'busy'
  return (
    <IconButton
      size="xs"
      side="top"
      label={busy ? forkReplyBusyLabel : forkReplyLabel}
      aria-disabled={busy || undefined}
      aria-busy={busy || undefined}
      onClick={busy ? undefined : onFork}
      className={cn(
        'text-chat-foreground-faint hover:text-chat-foreground',
        !busy && !revealed && revealOnReply,
        busy && 'cursor-default'
      )}
    >
      {busy ? <PendingIcon /> : <BranchAltIcon />}
    </IconButton>
  )
}

/**
 * Variant B: one "More actions" control after Copy and the time whose menu holds Fork from this response, so
 * the reply's row stays one icon however many actions a reply gains. Busy shows on the trigger.
 */
export function ForkReplyMenu({
  view,
  onFork,
  revealed,
  defaultOpen
}: ForkReplyActionProps & {
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}) {
  const busy = view.state === 'busy'
  if (busy)
    return (
      <IconButton
        size="xs"
        side="top"
        label={forkReplyBusyLabel}
        aria-disabled
        aria-busy
        className="cursor-default text-chat-foreground-faint"
      >
        <PendingIcon />
      </IconButton>
    )
  return (
    <DropdownMenu modal={false} defaultOpen={defaultOpen}>
      <DropdownMenuTrigger asChild>
        <IconButton
          size="xs"
          side="top"
          label="More actions for this response"
          tooltip="More actions"
          className={cn(
            'text-chat-foreground-faint hover:text-chat-foreground data-[state=open]:text-chat-foreground data-[state=open]:opacity-100',
            !revealed && revealOnReply
          )}
        >
          <DotsHorizontalIcon />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent side="bottom" align="start" onFocusOutside={defaultOpen ? stayOpen : undefined}>
        <DropdownMenuItem onSelect={onFork}>
          <BranchAltIcon />
          {forkReplyLabel}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const stayOpen = (event: Event) => event.preventDefault()

type ForkMarkerProps = {
  marker: ForkMarkerView
  /** Opens the other Session; offered only while it exists. */
  onOpen: () => void
}

/**
 * Variant A: the marker as one faint line, the other Session named and Open inline, like the
 * usage-limit line (GEN-72). A deleted Session leaves the sentence and no action.
 */
export function ForkMarkerLine({ marker, onOpen }: ForkMarkerProps) {
  return (
    <div data-slot="fork-marker" data-direction={marker.direction}>
      <PlainNotice icon={<BranchAltIcon />}>
        {marker.title ? (
          <>
            <span className="mr-1">
              {forkMarkerLead(marker)} <span className="text-chat-foreground">{marker.title}</span>
            </span>
            <Button variant="ghost" size="2xs" aria-label={`Open ${marker.title}`} onClick={onOpen}>
              Open
            </Button>
          </>
        ) : (
          forkMarkerDeleted(marker)
        )}
      </PlainNotice>
    </div>
  )
}

/**
 * Variant B: the marker as a well that marks the boundary between the two histories: the other
 * Session named with Open, and a second line saying which Turns belong where.
 */
export function ForkMarkerWell({ marker, onOpen }: ForkMarkerProps) {
  const boundary = forkMarkerBoundary(marker)
  return (
    <section
      data-slot="fork-marker"
      data-direction={marker.direction}
      aria-label={marker.title ? `${forkMarkerLead(marker)} ${marker.title}` : forkMarkerDeleted(marker)}
      className="flex items-center gap-3 surface-inset px-3 py-2 text-sm text-chat-foreground"
    >
      <BranchAltIcon aria-hidden="true" className="size-4 shrink-0 text-chat-foreground-faint" />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        {/* A long title wraps rather than being cut, so it needs no tooltip to be read whole. */}
        <p className="break-words">
          {marker.title ? (
            <>
              <span className="text-chat-foreground-faint">{forkMarkerLead(marker)} </span>
              <span className="font-medium text-chat-foreground-strong">{marker.title}</span>
            </>
          ) : (
            <span className="text-chat-foreground-faint">{forkMarkerDeleted(marker)}</span>
          )}
        </p>
        {boundary ? <p className="text-xs text-chat-foreground-faint">{boundary}</p> : null}
      </div>
      {marker.title ? (
        <Button variant="outline" size="sm" aria-label={`Open ${marker.title}`} onClick={onOpen}>
          Open
        </Button>
      ) : null}
    </section>
  )
}

/**
 * Variant B of the inherited history: the Turns before the fork point fold behind one quiet line
 * that names where they came from; the fork point's own Turn stays open above the marker.
 * Variant A needs nothing of its own: inherited Turns are ordinary Turns that keep the reply's
 * time and drop its actions. The line's chevron shows on hover and focus, as on the Turn line,
 * since `DisclosureRow` draws it so; at rest the line reads as a quiet heading.
 */
export function InheritedHistoryFold({
  count,
  sourceTitle,
  children,
  defaultExpanded = false
}: {
  count: number
  sourceTitle?: string
  children: ReactNode
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  return (
    <div data-slot="inherited-history" className="flex flex-col gap-6">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)}>
        {inheritedFoldLabel(count, sourceTitle)}
      </DisclosureRow>
      {expanded ? children : null}
    </div>
  )
}

/**
 * Variant A of the carried line: it opens the message's bubble, before any Skills, as a sent
 * message names its Skills (GEN-75).
 */
export function CarriedForkLead({ carried }: { carried: CarriedForkView }) {
  return (
    <p data-slot="carried-fork" className="flex items-start gap-1 text-xs text-chat-foreground-faint">
      <BranchAltIcon aria-hidden="true" className="mt-0.5 size-3 shrink-0" />
      <span className="min-w-0 break-words">{carriedForkLine(carried)}</span>
    </p>
  )
}

/** Variant B of the carried line: above the bubble, where its attachments sit. */
export function CarriedForkAbove({ carried }: { carried: CarriedForkView }) {
  return (
    <p data-slot="carried-fork" className="flex max-w-4/5 items-start gap-1 px-1 text-xs text-chat-foreground-faint">
      <BranchAltIcon aria-hidden="true" className="mt-0.5 size-3 shrink-0" />
      <span className="min-w-0 break-words">{carriedForkLine(carried)}</span>
    </p>
  )
}
