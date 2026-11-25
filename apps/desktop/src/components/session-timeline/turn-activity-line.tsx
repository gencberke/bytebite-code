import { ClockIcon } from '@/components/ui/icons'
import { Spinner, WorkingRing } from '@/components/ui/spinner'

/**
 * The live line after the last Item while a turn winds down: "Stopping…" or "Finalizing changes…".
 * A turn at work ends with `TurnWorkingLine` instead (D-55).
 */
export function TurnActivityLine({ label }: { label: string }) {
  return (
    <div
      data-slot="turn-activity-line"
      role="status"
      className="flex min-h-control-sm items-center gap-1 px-1 text-sm text-chat-foreground"
    >
      {/* With reduced motion a still hourglass stands in for the spinner. */}
      <Spinner className="size-3.5 motion-reduce:hidden" />
      <ClockIcon aria-hidden="true" className="hidden size-3.5 motion-reduce:block" />
      <span>{label}</span>
    </div>
  )
}

/**
 * The line that ends a turn while it works: the ring that marks an agent at work in the sidebar,
 * then "Working". The owner brought it back without the hourglass and chose the ring
 * (2026-11-20, GEN-130); the ring is dashed and stationary.
 */
export function TurnWorkingLine() {
  return (
    <div
      data-slot="turn-activity-line"
      role="status"
      className="flex min-h-control-sm items-center gap-1 px-1 text-sm text-chat-foreground-faint"
    >
      {/* The ring sits in the icon column of the rows above it, so "Working" starts at 24px. */}
      <span className="flex size-4 shrink-0 items-center justify-center">
        <WorkingRing />
      </span>
      <span>Working</span>
    </div>
  )
}
