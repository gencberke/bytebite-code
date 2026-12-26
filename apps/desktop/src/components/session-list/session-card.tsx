import type { ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ArchiveIcon, FolderGit2Icon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { ProjectIcon } from './project-icon'
import { SessionAge, useShownState, type SessionActivity } from './session-activity-time'
import { deviceIcon } from '@/components/remote/remote-view'
import {
  sessionStateLabel,
  type BranchView,
  type ProjectView,
  type SessionDevice,
  type SessionRowView
} from './session-list-view'
import { activityLabels } from './session-list-wording'
import { SessionMetaLine } from './session-meta-line'
import { SessionStateIcon } from './session-state-icon'
import { SessionSurface } from './session-surface'
import type { SessionPreviewView } from './session-preview-view'
import { SessionTitleEditor } from './session-title-editor'

type SessionCardProps = {
  preview?: SessionPreviewView
  /** A Session without a Project has none; its card says so where the Project would be. */
  session: Omit<SessionRowView, 'project' | 'timeLabel'> & {
    project?: ProjectView
    device?: SessionDevice
  } & SessionActivity
  current?: boolean
  childrenExpanded?: boolean
  onSelect?: () => void
  /** The title is being renamed in place. */
  renaming?: boolean
  onRenameCommit?: (title: string) => void
  onRenameCancel?: () => void
  onToggleChildren?: () => void
  /** The card's "···" menu; with a pointer it shows on hover or focus, in the state mark's place. */
  actions?: ReactNode
  onArchive?: () => void
}

/**
 * Session card of the activity view, three lines: the Project and its branch or worktree, then the
 * state as its icon alone (owner, 2026-12-03); the title; the latest Turn with the harness mark at
 * its end.
 */
export function SessionCard({
  preview,
  session,
  current,
  childrenExpanded,
  onSelect,
  renaming,
  onRenameCommit,
  onRenameCancel,
  onToggleChildren,
  actions,
  onArchive
}: SessionCardProps) {
  const state = useShownState(session)
  // As on the Session row, the actions take the end of the line instead of narrowing it.
  const showActions = actions || onArchive
  const hiddenUnderActions =
    showActions &&
    'can-hover:group-hover/session:invisible can-hover:group-focus-within/session:invisible can-hover:group-has-[[data-state=open]]/session:invisible'

  return (
    <SessionSurface
      preview={preview}
      label={session.title}
      description={[
        state === 'idle' ? undefined : sessionStateLabel[state],
        session.project?.name ?? activityLabels.withoutProject,
        session.device && `On ${session.device.name}${session.device.online ? '' : `, ${activityLabels.offline}`}`,
        session.branch?.kind === 'worktree' ? `Worktree ${session.branch.name}` : undefined
      ]
        .filter(Boolean)
        .join(', ')}
      current={current}
      onSelect={onSelect}
      className={cn('gap-1 px-2 py-2', showActions && 'group/session')}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        <ProjectAndWorktree project={session.project} device={session.device} branch={session.branch} />
        <span
          className={cn(
            'flex shrink-0 items-center gap-1.5 text-xs text-sidebar-secondary-foreground',
            onArchive && 'can-hover:min-w-12 can-hover:justify-end',
            hiddenUnderActions
          )}
        >
          <SessionStateIcon state={state} />
          <SessionAge session={session} />
        </span>
        {showActions ? (
          <div
            className="flex can-hover:absolute can-hover:inset-y-0 can-hover:right-0 can-hover:items-center can-hover:opacity-0 can-hover:group-hover/session:opacity-100 can-hover:group-focus-within/session:opacity-100 can-hover:group-has-[[data-state=open]]/session:opacity-100"
            onClick={(event) => event.stopPropagation()}
            onKeyDown={(event) => event.stopPropagation()}
          >
            {onArchive && (
              <IconButton
                size="xs"
                label={`Archive ${session.title}`}
                tooltip="Archive"
                className="text-sidebar-secondary-foreground"
                onClick={onArchive}
              >
                <ArchiveIcon />
              </IconButton>
            )}
            {actions}
          </div>
        ) : null}
      </div>
      {renaming && onRenameCommit && onRenameCancel ? (
        <SessionTitleEditor
          title={session.title}
          onCommit={onRenameCommit}
          onCancel={onRenameCancel}
          className="text-row"
        />
      ) : (
        <span className={cn('text-fade text-row', session.unread && 'font-medium')}>{session.title}</span>
      )}
      <SessionMetaLine session={session} childrenExpanded={childrenExpanded} onToggleChildren={onToggleChildren} />
    </SessionSurface>
  )
}

/**
 * Where the Session works: its Project (or that it has none), the computer it runs on when the
 * list holds several, and, when the Session runs in its own
 * worktree, that worktree's mark and the branch it has checked out. A plain checkout's branch is
 * left to the Session's details: it moves with every switch, so it says little about the Session.
 * One line that fades at its end, so a long worktree name ends before the state mark.
 */
function ProjectAndWorktree({
  project,
  device,
  branch
}: {
  project?: ProjectView
  device?: SessionDevice
  branch?: BranchView
}) {
  const Device = deviceIcon(device?.kind)
  const worktree = branch?.kind === 'worktree' ? branch : undefined
  return (
    <span className="flex min-w-0 flex-1 items-center gap-1.5 text-fade text-xs text-sidebar-secondary-foreground">
      {project ? <ProjectIcon className="size-3.5 shrink-0" /> : null}
      <span className="shrink-0">{project?.name ?? activityLabels.withoutProject}</span>
      {device ? (
        <span
          data-slot="session-device"
          title={device.name}
          className={cn('ml-1.5 flex shrink-0 items-center gap-1.5', !device.online && 'text-muted-foreground')}
        >
          <Device aria-hidden="true" className="size-3.5 shrink-0" />
          <bdi>{device.name}</bdi>
          {!device.online && <span>· {activityLabels.offline}</span>}
        </span>
      ) : null}
      {worktree ? (
        <span title={`Worktree · ${worktree.name}`} className="ml-1.5 flex shrink-0 items-center gap-1.5">
          <FolderGit2Icon aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">Worktree</span>
          {worktree.name}
        </span>
      ) : null}
    </span>
  )
}
