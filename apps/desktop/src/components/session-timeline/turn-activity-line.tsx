import { Hourglass } from 'lucide-react'
import { Spinner } from '@/components/ui/spinner'

/** The live line after the last Item while a turn runs: "Thinking", "Working…", "Stopping…". */
export function TurnActivityLine({ label }: { label: string }) {
  return (
    <div
      data-slot="turn-activity-line"
      role="status"
      className="flex min-h-control-sm items-center gap-1 px-1 text-sm text-chat-foreground"
    >
      {/* With reduced motion a still hourglass stands in for the spinner. */}
      <Spinner className="size-3.5 motion-reduce:hidden" />
      <Hourglass aria-hidden="true" className="hidden size-3.5 motion-reduce:block" />
      <span>{label}</span>
    </div>
  )
}
