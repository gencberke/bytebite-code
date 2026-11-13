import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import type { SessionRowView } from './session-list-view'
import { SessionMetaLine } from './session-meta-line'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

const depthIndent = ['', 'ml-4', 'ml-8'] as const

type SessionRowProps = {
  session: Omit<SessionRowView, 'project'>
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

/** Two-line session row of the project view: title, state and time; then branch, children, model. */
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
      className={cn('group/session gap-0.5 py-1.5 pr-2', underProject ? 'pl-14' : 'pl-2', depthIndent[depth])}
    >
      <div className="flex min-w-0 items-center gap-2">
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} />
        ) : (
          <span className={cn('min-w-0 flex-1 truncate text-row', session.unread && 'font-semibold')}>
            {session.title}
          </span>
        )}
        <SessionStateIcon state={session.state} />
        <span className="shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums">{session.timeLabel}</span>
        {actions ? (
          <div
            className="can-hover:opacity-0 can-hover:group-hover/session:opacity-100 can-hover:group-focus-within/session:opacity-100 can-hover:group-has-[[data-state=open]]/session:opacity-100"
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
