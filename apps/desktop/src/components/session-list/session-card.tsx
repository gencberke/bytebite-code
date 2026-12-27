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

/** The title and last activity above the workspace and harness. The Turn stays in SessionPreview. */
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
      className={cn('@container gap-0.5 px-2 py-1.5', showActions && 'group/session')}
    >
      <div className="relative flex min-w-0 items-center gap-2">
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor
            title={session.title}
            onCommit={onRenameCommit}
            onCancel={onRenameCancel}
            className="text-row"
          />
        ) : (
          <span className={cn('min-w-0 flex-1 text-fade text-row', session.unread && 'font-medium')}>
            {session.title}
          </span>
        )}
        <span
          className={cn(
            'flex shrink-0 items-center gap-1.5 text-xs text-sidebar-secondary-foreground',
            onArchive && 'can-hover:min-w-12 can-hover:justify-end',
            hiddenUnderActions
          )}
        >
          <SessionAge session={session} />
          <SessionStateIcon state={state} />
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
      <div className="flex min-w-0 items-center gap-2 text-xs text-sidebar-secondary-foreground">
        <ProjectAndWorktree project={session.project} device={session.device} branch={session.branch} />
        <SessionMetaLine
          session={{ provider: session.provider, childCount: session.childCount }}
          childrenExpanded={childrenExpanded}
          onToggleChildren={onToggleChildren}
        />
      </div>
    </SessionSurface>
  )
}

/**
 * Where the Session works: its Project (or that it has none), the computer it runs on when the
 * list holds several, and, when the Session runs in its own
 * worktree, that worktree's mark and the branch it has checked out. A plain checkout's branch is
 * left to the Session's details: it moves with every switch, so it says little about the Session.
 * Keep the harness visible, even with long device and branch names.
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
    <span className="flex min-w-0 flex-1 items-center gap-1.5">
      {project && <ProjectIcon className="hidden size-3.5 shrink-0 @min-[13rem]:block" />}
      <span className="min-w-0 truncate" title={project?.name}>
        {project?.name ?? activityLabels.withoutProject}
      </span>
      {device && (
        <>
          <span aria-hidden className="@min-[13rem]:hidden">
            ·
          </span>
          <Device aria-hidden="true" className="ml-1.5 hidden size-3.5 shrink-0 @min-[13rem]:block" />
          <bdi
            data-slot="session-device"
            title={device.name}
            className={cn('max-w-1/2 shrink-0 truncate', !device.online && 'text-muted-foreground')}
          >
            {device.name}
          </bdi>
          {!device.online && <span className="shrink-0">{activityLabels.offline}</span>}
        </>
      )}
      {worktree && (
        <span title={`Worktree · ${worktree.name}`} className="flex min-w-4 items-center gap-1.5">
          <FolderGit2Icon aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">Worktree</span>
          <span className="truncate">{worktree.name}</span>
        </span>
      )}
    </span>
  )
}
