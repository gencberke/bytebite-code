// Pending GEN-250 design (not approved): a Session row whose Session has background work running
// while no Turn is active. Drawn beside the approved `SessionRow`, whose layout it repeats, so the
// approved `SessionState` and its states fixture stay unchanged; adopted, `background` joins
// `SessionState` with this mark and label.
import { BackgroundWorkMark } from '@/components/session-timeline/background-task-row'
import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { SessionMetaLine } from './session-meta-line'
import { SessionSurface } from './session-surface'

/** The proposed state's accessible label. */
export const backgroundStateLabel = 'Background work running'

/** The proposed state's mark in the row's icon column, named for assistive technology. */
export function BackgroundStateIcon() {
  return (
    <span data-slot="session-state-icon" className="flex size-4 shrink-0 items-center justify-center">
      <BackgroundWorkMark />
      <span className="sr-only">{backgroundStateLabel}</span>
    </span>
  )
}

/**
 * The two-line row with the background mark where Working's ring would be. Its second line says
 * what runs ("npm run dev in background") or what it waits for ("Waiting for reviewer agent").
 */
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
