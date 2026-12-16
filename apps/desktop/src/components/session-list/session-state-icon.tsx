import { ActivityMark } from '@/components/ui/activity-mark'
import { cn } from '@/lib/class-names'
import { sessionStateLabel, type SessionState } from './session-list-view'

/** The state of a session as a small icon. An idle session shows nothing. */
export function SessionStateIcon({ state, className }: { state: SessionState; className?: string }) {
  if (state === 'idle') return null
  return (
    <span data-slot="session-state-icon" className={cn('flex size-4 shrink-0 items-center justify-center', className)}>
      <ActivityMark state={state} />
      <span className="sr-only">{sessionStateLabel[state]}</span>
    </span>
  )
}
