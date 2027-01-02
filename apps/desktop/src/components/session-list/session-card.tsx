import type { ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ArchiveIcon, FolderGit2Icon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { defaultSessionCards, type HarnessPlace, type SessionCardLayout } from '@/lib/session-card-layout'
import { ChildSessionsToggle } from './child-sessions-toggle'
import { ProjectIcon } from './project-icon'
import { ProviderMark } from './provider-mark'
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
  layout?: SessionCardLayout
  harness?: HarnessPlace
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
 * A Session in Activity. Every layout has the same parts, and every line starts where the title does:
 * after the harness mark, or at the card's edge while the mark sits at the bottom right. What the
 * user chose only places them (Settings → Sidebar).
 */
export function SessionCard({
  preview,
  session,
  layout = defaultSessionCards.layout,
  harness = defaultSessionCards.harness,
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
  const compact = layout === 'compact'
  const leads = harness === 'start'
  // The state icon's box, so the two share an axis down the list.
  const mark = <ProviderMark provider={session.provider} className="w-4 justify-center" />
  const reply = layout === 'reply' ? session.preview : undefined
  const detailsFirst = layout === 'details' || layout === 'reply'
  const showActions = !!(actions || onArchive)
  // With a pointer the actions take the first line's end from the age and state; the title or the
  // Project gives way only then, so at rest the words run up to the marks.
  const end = cn(
    'flex shrink-0 items-center justify-end gap-1.5 empty:-ml-2',
    showActions &&
      'can-hover:group-hover/session:invisible can-hover:group-focus-within/session:invisible can-hover:group-has-[[data-state=open]]/session:invisible',
    showActions &&
      (onArchive && actions
        ? 'can-hover:group-hover/session:min-w-12 can-hover:group-focus-within/session:min-w-12 can-hover:group-has-[[data-state=open]]/session:min-w-12'
        : 'can-hover:group-hover/session:min-w-6 can-hover:group-focus-within/session:min-w-6 can-hover:group-has-[[data-state=open]]/session:min-w-6')
  )
  const children = session.childCount > 0 && (
    <ChildSessionsToggle count={session.childCount} expanded={childrenExpanded} onToggle={onToggleChildren} />
  )
  const age = <SessionAge session={session} />
  const place = (
    <SessionPlace
      project={session.project}
      device={session.device}
      branch={session.branch}
      deviceAtEnd={!detailsFirst}
    />
  )
  const title = (
    <>
      {leads && mark}
      {renaming && onRenameCommit && onRenameCancel ? (
        <SessionTitleEditor
          title={session.title}
          onCommit={onRenameCommit}
          onCancel={onRenameCancel}
          className="text-row"
        />
      ) : (
        <span
          data-slot="session-title"
          className={cn(
            'min-w-0 flex-1 text-fade text-row',
            session.unread && 'font-medium',
            state === 'idle' && !session.unread && !current && 'text-sidebar-resting-foreground'
          )}
        >
          {session.title}
        </span>
      )}
    </>
  )
  const buttons = showActions && (
    <div
      className="-my-1 flex can-hover:absolute can-hover:inset-y-0 can-hover:right-0 can-hover:items-center can-hover:opacity-0 can-hover:group-hover/session:opacity-100 can-hover:group-focus-within/session:opacity-100 can-hover:group-has-[[data-state=open]]/session:opacity-100"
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
  )
  const line = 'relative flex min-w-0 items-center gap-2'
  const quiet = 'text-xs text-sidebar-secondary-foreground'
  // The title leads, then the reply. The current card's fill costs contrast, so there it fades less.
  const faint = cn('text-xs', current ? 'text-muted-foreground' : 'text-sidebar-faint')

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
      className={cn('gap-0.5 px-2', compact ? 'py-1' : 'py-1.5', showActions && 'group/session')}
    >
      {detailsFirst ? (
        <>
          <div className={cn(line, faint, 'min-h-4', leads && 'pl-6')}>
            {place}
            <span className={end}>
              {children}
              {age}
              <SessionStateIcon state={state} />
            </span>
            {buttons}
          </div>
          <div className={line}>
            {title}
            {!leads && !reply && mark}
          </div>
          {reply && (
            <div className={cn(line, leads && 'pl-6')}>
              <p data-slot="session-reply" className="min-w-0 flex-1 text-fade text-xs text-muted-foreground">
                {reply}
              </p>
              {!leads && mark}
            </div>
          )}
        </>
      ) : compact ? (
        <div className={line}>
          {title}
          <span className={cn(end, quiet)}>
            {children}
            <SessionPlaceMarks project={session.project} device={session.device} />
            {state === 'idle' ? age : <SessionStateIcon state={state} />}
            {!leads && mark}
          </span>
          {buttons}
        </div>
      ) : (
        <>
          <div className={line}>
            {title}
            <span className={end}>
              <SessionStateIcon state={state} />
            </span>
            {buttons}
          </div>
          <div className={cn(line, faint, leads && 'pl-6')}>
            {place}
            {children}
            {age}
            {!leads && mark}
          </div>
        </>
      )}
    </SessionSurface>
  )
}

/**
 * Where the Session works: its Project (or that it has none), the computer it runs on when the card
 * names it, and, when the Session runs in its own worktree, that worktree's mark and the branch it
 * has checked out. A plain checkout's branch is left to the Session's details: it moves with every
 * switch, so it says little about the Session.
 */
function SessionPlace({
  project,
  device,
  branch,
  deviceAtEnd
}: {
  project?: ProjectView
  device?: SessionDevice
  branch?: BranchView
  /** Beside the age instead of after the Project. */
  deviceAtEnd: boolean
}) {
  const Device = deviceIcon(device?.kind)
  const worktree = branch?.kind === 'worktree' ? branch : undefined
  return (
    <span className="flex min-w-0 flex-1 items-center gap-1.5">
      {project && <ProjectIcon className="size-3.5" />}
      <span className="min-w-0 truncate" title={project?.name}>
        {project?.name ?? activityLabels.withoutProject}
      </span>
      {worktree && (
        <span
          title={`Worktree · ${worktree.name}`}
          className="flex min-w-3.5 shrink-99 items-center gap-1 overflow-hidden"
        >
          <FolderGit2Icon aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">Worktree</span>
          <span className="truncate">{worktree.name}</span>
        </span>
      )}
      {device && (
        <span
          title={deviceTitle(device)}
          className={cn(
            'flex max-w-1/2 min-w-8 shrink-4 items-center gap-1',
            deviceAtEnd && 'ml-auto',
            device.online ? 'text-muted-foreground' : 'text-sidebar-faint'
          )}
        >
          <Device aria-hidden="true" className="size-3.5 shrink-0" />
          <bdi data-slot="session-device" className="truncate">
            {device.name}
          </bdi>
          {!device.online && <span className="sr-only">{activityLabels.offline}</span>}
        </span>
      )}
    </span>
  )
}

/** The same on one line, where only marks fit: the Project's, and the computer's when the card names it. */
function SessionPlaceMarks({ project, device }: { project?: ProjectView; device?: SessionDevice }) {
  const Device = deviceIcon(device?.kind)
  return (
    <>
      {device && (
        <span title={deviceTitle(device)} className={cn('flex', !device.online && 'text-muted-foreground')}>
          <Device aria-hidden="true" className="size-3.5" />
        </span>
      )}
      {project && (
        <span title={project.name} className="flex">
          <ProjectIcon className="size-3.5" />
        </span>
      )}
    </>
  )
}

const deviceTitle = (device: SessionDevice) =>
  device.online ? device.name : `${device.name} · ${activityLabels.offline}`
