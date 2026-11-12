/** How many sessions are running a turn. Shows nothing when none is. */
export function WorkingSessionsCount({ count }: { count: number }) {
  if (count === 0) return null
  return (
    <span data-slot="working-sessions-count" className="inline-flex h-5 items-center gap-1.5 px-1 tabular-nums">
      <span aria-hidden="true" className="block size-3 animate-spin rounded-full border-2 border-agent-working border-t-transparent motion-reduce:animate-none" />
      {count} working
    </span>
  )
}
