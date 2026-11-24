import { CircleCheck, CircleDashed, CircleX, MessageCircleQuestion, ShieldAlert } from 'lucide-react'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { WorkingRing } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import { sessionStateLabel, type SessionState } from './session-list-view'

const iconClass = 'size-3.5'

function StateGlyph({ state }: { state: Exclude<SessionState, 'idle'> }) {
  switch (state) {
    case 'working':
      return <WorkingRing />
    case 'background':
      return <BackgroundTaskMark className="text-sidebar-secondary-foreground" />
    case 'needs-approval':
      return <ShieldAlert className={cn(iconClass, 'text-agent-question')} />
    case 'needs-answer':
      return <MessageCircleQuestion className={cn(iconClass, 'text-agent-question')} />
    case 'done':
      return <CircleCheck className={cn(iconClass, 'text-status-success')} />
    case 'failed':
      return <CircleX className={cn(iconClass, 'text-destructive')} />
    case 'error':
      return <span className="block size-2 rounded-full bg-destructive" />
    case 'delivery-unconfirmed':
      return <CircleDashed className={cn(iconClass, 'text-status-warning')} />
  }
}

/** The state of a session as a small icon. An idle session shows nothing. */
export function SessionStateIcon({ state, className }: { state: SessionState; className?: string }) {
  if (state === 'idle') return null
  return (
    <span data-slot="session-state-icon" className={cn('flex size-4 shrink-0 items-center justify-center', className)}>
      <span aria-hidden="true" className="contents">
        <StateGlyph state={state} />
      </span>
      <span className="sr-only">{sessionStateLabel[state]}</span>
    </span>
  )
}
