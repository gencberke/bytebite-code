import { useContext, useSyncExternalStore, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { PresentationClock } from '@/lib/presentation-clock'
import { SessionMetaLine } from './session-meta-line'
import { activityTimeLabel } from './session-list-wording'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

const depthIndent = ['', 'ml-4', 'ml-8'] as const

type SessionRowProps = {
  session: Omit<SessionRowView, 'project' | 'timeLabel'> & ({ timeLabel: string } | { lastActivityAtMs: number })
  current?: boolean
  /** Nesting level for child sessions shown under their parent. */
  depth?: 0 | 1 | 2
  /** Inside a project group: the title starts where the project name starts (past the tile). */
  underProject?: boolean
  childrenExpanded?: boolean
  onSelect?: () => void
  /** The title is being renamed in place. */
  renaming?: boolean
  onRenameCommit?: (title: string) => void
  onRenameCancel?: () => void
  onToggleChildren?: () => void
  actions?: ReactNode
}

/** Only the displayed age subscribes to minute ticks, and only a changed label renders again. */
function SessionActivityTime({ timestamp }: { timestamp: number }) {
  const clock = useContext(PresentationClock)
  const subscribe = clock.subscribeMinute ?? clock.subscribe
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(subscribe, () => activityTimeLabel(timestamp, now()))
}

/**
 * Two-line session row of the project view: title, state and time; then the latest turn with
 * child sessions, a worktree, the model and its provider's mark at its end.
 */
export function SessionRow({
  session,
  current,
  depth = 0,
  underProject,
  childrenExpanded,
  onSelect,
  renaming,
  onRenameCommit,
  onRenameCancel,
  onToggleChildren,
  actions
}: SessionRowProps) {
  return (
    <SessionSurface
      label={session.title}
      current={current}
      onSelect={onSelect}
      className={cn('group/session gap-0.5 py-1.5 pr-2', underProject ? 'pl-8' : 'pl-2', depthIndent[depth])}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} />
        ) : (
          <span className={cn('min-w-0 flex-1 truncate text-row', session.unread && 'font-medium')}>
            {session.title}
          </span>
        )}
        <SessionStateIcon state={session.state} />
        <span
          className={cn(
            'shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums',
            // With a pointer, the actions take the time's place instead of narrowing the row.
            actions &&
              'can-hover:group-hover/session:invisible can-hover:group-focus-within/session:invisible can-hover:group-has-[[data-state=open]]/session:invisible'
          )}
        >
          {'timeLabel' in session ? session.timeLabel : <SessionActivityTime timestamp={session.lastActivityAtMs} />}
        </span>
        {actions ? (
          <div
            className="flex can-hover:absolute can-hover:inset-y-0 can-hover:right-0 can-hover:items-center can-hover:opacity-0 can-hover:group-hover/session:opacity-100 can-hover:group-focus-within/session:opacity-100 can-hover:group-has-[[data-state=open]]/session:opacity-100"
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => event.stopPropagation()}
          >
            {actions}
          </div>
        ) : null}
      </div>
      <SessionMetaLine session={session} childrenExpanded={childrenExpanded} onToggleChildren={onToggleChildren} />
    </SessionSurface>
  )
}
