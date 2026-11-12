import { Hourglass, Loader2 } from 'lucide-react'

/** The live line after the last Item while a turn runs: "Thinking", "Working…", "Stopping…". */
export function TurnActivityLine({ label }: { label: string }) {
  return (
    <div data-slot="turn-activity-line" role="status" className="flex min-h-6.5 items-center gap-2 px-1 text-sm text-chat-foreground">
      <Loader2 aria-hidden="true" className="size-4 animate-spin motion-reduce:hidden" />
      <Hourglass aria-hidden="true" className="hidden size-4 motion-reduce:block" />
      <span>{label}</span>
    </div>
  )
}
