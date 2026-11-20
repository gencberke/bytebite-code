import { WorkingRing } from '@/components/ui/spinner'

/** How many sessions are running a turn. Shows nothing when none is. */
export function WorkingSessionsCount({ count }: { count: number }) {
  if (count === 0) return null
  return (
    <span data-slot="working-sessions-count" className="inline-flex h-control-2xs items-center gap-1.5 px-1 whitespace-nowrap tabular-nums">
      <WorkingRing />
      {count} working
    </span>
  )
}
