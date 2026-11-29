import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { ProjectIcon } from './project-icon'
import { SessionAge, useShownState, type SessionActivity } from './session-activity-time'
import { sessionStateLabel, type ProjectView, type SessionRowView } from './session-list-view'
import { activityLabels } from './session-list-wording'
import { SessionMetaLine } from './session-meta-line'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

type SessionCardProps = {
  /** A Session without a Project has none; its card says so where the Project would be. */
  session: Omit<SessionRowView, 'project' | 'timeLabel'> & { project?: ProjectView } & SessionActivity
  current?: boolean
  /** In Needs you, the state label replaces the time so the reason to act reads first. */
  showStateLabel?: boolean
  childrenExpanded?: boolean
  onSelect?: () => void
  /** The title is being renamed in place. */
  renaming?: boolean
  onRenameCommit?: (title: string) => void
  onRenameCancel?: () => void
  onToggleChildren?: () => void
  /** The card's "···" menu; with a pointer it shows on hover or focus, in the state and time's place. */
  actions?: ReactNode
}

/**
 * Session card of the activity view, three lines: project, state and time; the title; the latest
 * turn with the provider's mark at its end.
 */
export function SessionCard({
  session,
  current,
  showStateLabel,
  childrenExpanded,
  onSelect,
  renaming,
  onRenameCommit,
  onRenameCancel,
  onToggleChildren,
  actions
}: SessionCardProps) {
  const state = useShownState(session)
  const labelled = showStateLabel && state !== 'idle'
  // As on the Session row, the actions take the end of the line instead of narrowing it.
  const hiddenUnderActions =
    actions &&
    'can-hover:group-hover/session:invisible can-hover:group-focus-within/session:invisible can-hover:group-has-[[data-state=open]]/session:invisible'

  return (
    <SessionSurface
      label={session.title}
      current={current}
      onSelect={onSelect}
      className={cn('gap-1 px-2 py-2', actions && 'group/session')}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        {session.project ? <ProjectIcon className="size-3.5 text-sidebar-secondary-foreground" /> : null}
        {/* The project is required to act on a card, so it keeps its name; the state label gives way first. */}
        <span className="max-w-1/2 shrink-0 truncate text-xs text-sidebar-secondary-foreground">
          {session.project?.name ?? activityLabels.withoutProject}
        </span>
        <span
          className={cn(
            'flex min-w-0 flex-1 items-center justify-end gap-2 text-xs text-sidebar-secondary-foreground',
            hiddenUnderActions
          )}
        >
          <SessionStateIcon state={state} />
          <span className="min-w-0 truncate tabular-nums">
            {labelled ? sessionStateLabel[state] : <SessionAge session={session} />}
          </span>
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
      {renaming && onRenameCommit && onRenameCancel ? (
        <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} className="text-row" />
      ) : (
        <span
          className={cn(
            'truncate text-row',
            session.unread && 'font-medium'
          )}
        >
          {session.title}
        </span>
      )}
      <SessionMetaLine
        session={session}
        childrenExpanded={childrenExpanded}
        onToggleChildren={onToggleChildren}
      />
    </SessionSurface>
  )
}
