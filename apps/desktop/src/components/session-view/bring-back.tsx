// Pending (GEN-67): Bring back in a fork (docs/specs/session-fork.md, "Bring back"). The name is
// the spec's recommendation over T3 Code's "Merge back" (open question 4); nothing is wired yet.
import { ArrowCurvedRightIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'

/** Whether the fork can stage its work on its source now. */
export type BringBackView = {
  sourceTitle: string
  state: 'available' | 'unavailable' | 'busy'
  /** Why it cannot act now, from the spec's refusals. */
  reason?: string
}

export const bringBackLabel = (view: BringBackView) => `Bring back to ${view.sourceTitle}`
export const bringBackBusyLabel = 'Bringing back…'

/** The return glyph: Steer's curved arrow turned back toward the source. */
export function BringBackIcon({ className }: { className?: string }) {
  return <ArrowCurvedRightIcon aria-hidden="true" className={cn('-scale-x-100', className)} />
}

type BringBackButtonProps = {
  view: BringBackView
  onBringBack: () => void
  /** Fixtures only: show the tooltip without a pointer. */
  tooltipOpen?: boolean
}

/**
 * Variant A (recommended): a labelled control at the window bar's end, before Fork session, so a
 * fork always shows the way back and names where it goes. Its label truncates; the tooltip holds
 * it whole. Unavailable, it stays, disabled, inside a focusable wrapper whose name and tooltip
 * give the reason (the queue's Steer does the same); busy, the spinner takes the icon's place and
 * the label names the wait.
 */
export function BringBackButton({ view, onBringBack, tooltipOpen }: BringBackButtonProps) {
  const label = bringBackLabel(view)
  if (view.state === 'busy')
    return (
      <Button variant="ghost" size="sm" disabled aria-busy className="max-w-56 text-muted-foreground">
        <Spinner />
        <span className="truncate">{bringBackBusyLabel}</span>
      </Button>
    )
  const unavailable = view.state === 'unavailable'
  const button = (
    <Button
      variant="ghost"
      size="sm"
      disabled={unavailable}
      onClick={onBringBack}
      className="max-w-56 text-muted-foreground"
    >
      <BringBackIcon />
      <span className="truncate">{label}</span>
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
      <TooltipContent side="bottom">{unavailable ? view.reason : label}</TooltipContent>
    </Tooltip>
  )
}
