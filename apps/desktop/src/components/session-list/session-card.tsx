import { cn } from '@/lib/class-names'
import { ProjectTile } from './project-tile'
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

/** Full session card of the activity view: project and state, title, preview, meta line. */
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
    <SessionSurface label={session.title} current={current} onSelect={onSelect} className="gap-1 px-2.5 py-2">
      <div className="flex min-w-0 items-center gap-2">
        <ProjectTile project={session.project} className="size-4" />
        <span className="min-w-0 flex-1 truncate text-xs text-sidebar-secondary-foreground">{session.project.name}</span>
        <SessionStateIcon state={session.state} />
        <span className="shrink-0 text-xs text-sidebar-secondary-foreground tabular-nums">
          {labelled ? sessionStateLabel[session.state] : session.timeLabel}
        </span>
      </div>
      {renaming && onRenameCommit && onRenameCancel ? (
        <SessionTitleEditor title={session.title} onCommit={onRenameCommit} onCancel={onRenameCancel} className="text-sm" />
      ) : (
        <span
          className={cn(
            // The title is what the card is read by: one step above the row text.
            'truncate text-sm',
            session.unread && 'font-semibold'
          )}
        >
          {session.title}
        </span>
      )}
      <p className="truncate text-xs text-muted-foreground">{session.preview}</p>
      <SessionMetaLine
        session={session}
        childrenExpanded={childrenExpanded}
        onToggleChildren={onToggleChildren}
      />
    </SessionSurface>
  )
}
