// Pending (GEN-67): Bring back in a fork (docs/specs/session-fork.md, "Bring back"). The name is
// the spec's recommendation over T3 Code's "Merge back" (open question 4), which the fixtures
// show beside it; nothing is wired yet.
import { BranchAltIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'

/** Whether the fork can stage its work on its source now. */
export type BringBackView = {
  sourceTitle: string
  state: 'available' | 'unavailable' | 'busy'
  /** Why it cannot act now, from the spec's refusals. */
  reason?: string
}

/** The action's verb: the spec's recommendation, or T3 Code's, for the owner to compare. */
export type BringBackVerb = 'Bring back' | 'Merge back'

export const bringBackLabel = (view: BringBackView, verb: BringBackVerb = 'Bring back') =>
  `${verb} to ${view.sourceTitle}`
export const bringBackBusyLabel = (verb: BringBackVerb = 'Bring back') =>
  verb === 'Bring back' ? 'Bringing back…' : 'Merging back…'

/**
 * The fork's glyph turned back toward its source, so the way back reads as Fork's reverse. A
 * proposal: it needs the owner's OK, or a glyph of its own in `components/ui/icons`.
 */
export function BringBackIcon({ className }: { className?: string }) {
  return <BranchAltIcon aria-hidden="true" className={cn('-scale-x-100', className)} />
}

type BringBackButtonProps = {
  view: BringBackView
  onBringBack: () => void
  verb?: BringBackVerb
  /** Fixtures only: show the tooltip without a pointer. */
  tooltipOpen?: boolean
}

/**
 * Variant A (recommended): a labelled control at the window bar's end, before Fork session, so a
 * fork always shows the way back. Its visible label is the verb alone; its name and tooltip say
 * where it goes. Unavailable, it stays, disabled, inside a focusable wrapper whose name and
 * tooltip give the reason (the queue's Steer does the same); busy, it keeps focus
 * (`aria-disabled`), the wait mark takes the icon's place and the label names the wait.
 */
export function BringBackButton({ view, onBringBack, verb = 'Bring back', tooltipOpen }: BringBackButtonProps) {
  const label = bringBackLabel(view, verb)
  if (view.state === 'busy')
    return (
      <Button variant="ghost" size="sm" aria-disabled aria-busy className="cursor-default text-muted-foreground">
        <PendingIcon />
        <span>{bringBackBusyLabel(verb)}</span>
      </Button>
    )
  const unavailable = view.state === 'unavailable'
  const button = (
    <Button
      variant="ghost"
      size="sm"
      disabled={unavailable}
      aria-label={unavailable ? undefined : label}
      onClick={onBringBack}
      className="text-muted-foreground"
    >
      <BringBackIcon />
      <span>{verb}</span>
    </Button>
  )
  return (
    <Tooltip open={tooltipOpen}>
      <TooltipTrigger asChild>
        {unavailable ? (
          <span
            className="inline-flex rounded-md focus-ring"
            tabIndex={0}
            aria-label={`${label}: ${view.reason ?? ''}`}
          >
            {button}
          </span>
        ) : (
          button
        )}
      </TooltipTrigger>
      <TooltipContent side="bottom">{unavailable ? `${label}: ${view.reason ?? ''}` : label}</TooltipContent>
    </Tooltip>
  )
}
