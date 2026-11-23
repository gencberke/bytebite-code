import { cn } from '@/lib/class-names'
import { ProjectIcon } from './project-icon'
import { sessionStateLabel, type SessionCardView } from './session-list-view'
import { SessionMetaLine } from './session-meta-line'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import { SessionTitleEditor } from './session-title-editor'

type SessionCardProps = {
  session: SessionCardView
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
}

/**
 * Session card of the activity view, three lines: project, state and time; the title; the latest
 * turn with the model and its provider's mark at its end.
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
  onToggleChildren
}: SessionCardProps) {
  const labelled = showStateLabel && session.state !== 'idle'

  return (
    <SessionSurface label={session.title} current={current} onSelect={onSelect} className="gap-1 px-2 py-2">
      <div className="flex min-w-0 items-center gap-2">
        <ProjectIcon className="size-3.5 text-sidebar-secondary-foreground" />
        {/* The project is required to act on a card, so it keeps its name; the state label gives way first. */}
        <span className="max-w-1/2 shrink-0 truncate text-xs text-sidebar-secondary-foreground">{session.project.name}</span>
        <span className="flex min-w-0 flex-1 items-center justify-end gap-2 text-xs text-sidebar-secondary-foreground">
          <SessionStateIcon state={session.state} />
          <span className="min-w-0 truncate tabular-nums">
            {labelled ? sessionStateLabel[session.state] : session.timeLabel}
          </span>
        </span>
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
