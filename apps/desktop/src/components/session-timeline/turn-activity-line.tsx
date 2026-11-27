import { ClockIcon } from '@/components/ui/icons'
import { Spinner } from '@/components/ui/spinner'

/**
 * The live line after the last Item while a turn winds down: "Stopping…" or "Finalizing changes…".
 * A turn at work has no closing line: its line above the work says it is working (owner, 2026-11-27).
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
