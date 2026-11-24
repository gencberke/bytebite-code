// Pending GEN-250 design (not approved): a Session row whose Session has background tasks running
// while no Turn is active. Drawn beside the approved `SessionRow`, whose layout it repeats, so the
// approved `SessionState` and its fixtures stay unchanged; adopted, `background` joins
// `SessionState` with this mark. A working Turn shows Working's ring instead.
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { SessionMetaLine } from './session-meta-line'
import { SessionSurface } from './session-surface'

/** The proposed state's accessible label. */
export const backgroundStateLabel = 'Background tasks running'

/**
 * The proposed state's mark in the row's icon column: Working's dashed ring in the secondary text
 * step, so it reads as the same family but not as the agent at work.
 */
export function BackgroundStateIcon() {
  return (
    <span
      data-slot="session-state-icon"
      className="flex size-4 shrink-0 items-center justify-center text-sidebar-secondary-foreground"
    >
      <BackgroundTaskMark />
      <span className="sr-only">{backgroundStateLabel}</span>
    </span>
  )
}

/** The approved two-line row with the background mark where a state icon goes. */
export function BackgroundSessionRow({
  session,
  current,
  underProject
}: {
  session: Omit<SessionRowView, 'project' | 'state'>
  current?: boolean
  underProject?: boolean
}) {
  return (
    <SessionSurface
      label={session.title}
      current={current}
      className={cn('gap-0.5 py-1.5 pr-2', underProject ? 'pl-8' : 'pl-2')}
    >
      <div className="flex min-w-0 items-center gap-2">
        <span className={cn('min-w-0 flex-1 truncate text-row', session.unread && 'font-medium')}>{session.title}</span>
        <BackgroundStateIcon />
        <span className="shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums">{session.timeLabel}</span>
      </div>
      <SessionMetaLine session={session} />
    </SessionSurface>
  )
}
