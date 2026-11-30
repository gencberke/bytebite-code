import type { ReactNode } from 'react'
import { BranchIcon, FolderGit2Icon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { ProjectIcon } from './project-icon'
import { SessionAge, showsAge, useShownState, type SessionActivity } from './session-activity-time'
import { sessionStateLabel, type BranchView, type ProjectView, type SessionRowView } from './session-list-view'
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
 * Session card of the activity view, three lines: the Project and its branch or worktree, state
 * and time; the title; the latest Turn with the harness mark at its end.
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
        <ProjectAndBranch project={session.project} branch={session.branch} />
        <span
          className={cn(
            'flex shrink-0 items-center gap-2 text-xs text-sidebar-secondary-foreground',
            hiddenUnderActions
          )}
        >
          <SessionStateIcon state={state} />
          {labelled ? (
            <span className="whitespace-nowrap">{sessionStateLabel[state]}</span>
          ) : showsAge(state) ? (
            <span className="whitespace-nowrap tabular-nums">
              <SessionAge session={session} />
            </span>
          ) : null}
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
        <span className={cn('text-fade text-row', session.unread && 'font-medium')}>{session.title}</span>
      )}
      <SessionMetaLine
        session={session}
        childrenExpanded={childrenExpanded}
        onToggleChildren={onToggleChildren}
      />
    </SessionSurface>
  )
}

/**
 * Where the Session works: its Project (or that it has none) and the branch it is on; a worktree
 * shows its own mark before the branch it has checked out. One line that fades at its end, so a
 * long state label beside it shortens the branch first.
 */
function ProjectAndBranch({ project, branch }: { project?: ProjectView; branch?: BranchView }) {
  return (
    <span className="flex min-w-0 flex-1 items-center gap-1.5 text-fade text-xs text-sidebar-secondary-foreground">
      {project ? <ProjectIcon className="size-3.5 shrink-0" /> : null}
      <span className="shrink-0">{project?.name ?? activityLabels.withoutProject}</span>
      {branch ? (
        <span title={branchTitle(branch)} className="ml-1.5 flex shrink-0 items-center gap-1.5">
          {branch.kind === 'worktree' ? (
            <FolderGit2Icon aria-hidden="true" className="size-3.5 shrink-0" />
          ) : (
            <BranchIcon aria-hidden="true" className="size-3.5 shrink-0" />
          )}
          <span className="sr-only">{checkoutKind(branch)}</span>
          {branch.name}
        </span>
      ) : null}
    </span>
  )
}

/** Named as the composer names a checkout. */
function checkoutKind(branch: BranchView) {
  return branch.kind === 'worktree' ? 'Worktree' : branch.detached ? 'Detached HEAD' : 'Branch'
}

function branchTitle(branch: BranchView) {
  return `${checkoutKind(branch)} · ${branch.name}`
}
