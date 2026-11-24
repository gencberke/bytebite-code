import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { SessionMetaLine } from './session-meta-line'
import { SessionSurface } from './session-surface'

import { SessionStateIcon } from './session-state-icon'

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
        <SessionStateIcon state="background" />
        <span className="shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums">{session.timeLabel}</span>
      </div>
      <SessionMetaLine session={session} />
    </SessionSurface>
  )
}
