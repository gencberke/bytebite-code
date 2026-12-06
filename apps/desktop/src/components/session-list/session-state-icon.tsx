import {
  CheckCircleIcon,
  CircleDashedIcon,
  PauseSmIcon,
  QuestionMarkCircleIcon,
  ShieldKeyIcon,
  SpeedometerLatencySpeedIcon,
  XCircleIcon
} from '@/components/ui/icons'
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
      return <ShieldKeyIcon className={cn(iconClass, 'text-agent-question')} />
    case 'needs-answer':
      return <QuestionMarkCircleIcon className={cn(iconClass, 'text-agent-question')} />
    case 'paused':
      // The composer's paused-queue glyph, quiet like background tasks. Its bars sit inside the
      // glyph's box, so it takes the whole mark slot to read beside the circled marks.
      return <PauseSmIcon className="size-4 text-sidebar-secondary-foreground" />
    case 'done':
      return <CheckCircleIcon className={cn(iconClass, 'text-status-success')} />
    case 'failed':
      return <XCircleIcon className={cn(iconClass, 'text-destructive')} />
    case 'limited':
      // The status bar's Usage glyph, in the warning tone: a limit waits on time, not on a fix (GEN-72).
      return <SpeedometerLatencySpeedIcon className={cn(iconClass, 'text-status-warning')} />
    case 'error':
      return <span className="block size-2 rounded-full bg-destructive" />
    case 'delivery-unconfirmed':
      return <CircleDashedIcon className={cn(iconClass, 'text-status-warning')} />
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
