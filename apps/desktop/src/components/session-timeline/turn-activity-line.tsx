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
      <span>{label}</span>
    </div>
  )
}
