// Design (pending proposal, GEN-289; not approved, not wired into the app): the Session's details
// as the floating layout's column of small cards, after the owner's reference. The window bar's
// popover (`SessionInspector`) stays the fallback; both draw the same rows.
import {
  BranchIcon,
  EditPencilIcon,
  ExclamationMarkCircleIcon,
  FolderGit2Icon,
  FolderIcon,
  HandRaisedIcon,
  ShieldCheckIcon
} from '@/components/ui/icons'
import { FloatingCard } from '@/components/app-shell/floating-card'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { TaskRow, taskProgress } from '@/components/session-timeline/task-list'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { BackgroundTaskRows, ChangesRow, ContextRow, InspectorRow } from './session-inspector-rows'
import type { ChildSessionView, SessionDetailView } from './session-detail-view'

/** The runtime mode picker's glyphs (composer), so a mode reads the same in both places. */
const modeIcon = {
  ask: HandRaisedIcon,
  edits: EditPencilIcon,
  auto: ShieldCheckIcon,
  full: ExclamationMarkCircleIcon
}

type SessionDetailProps = {
  view: SessionDetailView
  onOpenChanges?: () => void
  /** Supplies the task's disclosure after its Turn has loaded, or reports an unavailable row. */
  onShowTask?: (id: string, finish: (disclosure?: HTMLButtonElement) => void) => void
  onStopTask?: (id: string) => void
  onOpenSession?: (id: string) => void
}

/**
 * The Session at a glance, as cards in the floating layout's detail column: where it works (folder,
 * branch, uncommitted changes), the Turn's tasks when shown here, its background tasks, the agent
 * (model, mode, context) and the Sessions it delegated to. Each card is short rows in a menu's
 * shape; a card with nothing to say leaves.
 */
export function SessionDetail({ view, onOpenChanges, onShowTask, onStopTask, onOpenSession }: SessionDetailProps) {
  const hasTasks = view.tasks.live.length > 0 || view.tasks.ended > 0
  return (
    // The shell's detail column (`FloatingShell`) stacks, scrolls and spaces the cards.
    <div data-slot="session-detail" className="contents">
      <WorkspaceCard view={view} onOpenChanges={onOpenChanges} />
      {view.taskList ? <TasksCard view={view} /> : null}
      {hasTasks ? (
        <FloatingCard label="Background tasks" heading>
          <BackgroundTaskRows
            tasks={view.tasks}
            onShowTask={onShowTask}
            onStopTask={onStopTask}
            // Nothing closes here: focus moves to the task's row in the conversation.
            onFound={(disclosure) => disclosure.focus({ preventScroll: true })}
          />
        </FloatingCard>
      ) : null}
      <AgentCard view={view} />
      {view.children?.length ? <ChildSessionsCard sessions={view.children} onOpen={onOpenSession} /> : null}
    </div>
  )
}

function WorkspaceCard({ view, onOpenChanges }: { view: SessionDetailView; onOpenChanges?: () => void }) {
  const { workspace } = view
  const git = workspace.git
  const parent = parentLabel(workspace.path)
  const BranchMark = view.worktree ? FolderGit2Icon : BranchIcon
  return (
    <FloatingCard label="Workspace">
      <InspectorRow
        icon={<FolderIcon />}
        trailing={
          parent ? (
            <span title={workspace.path} className="min-w-0 shrink truncate font-mono text-xs text-muted-foreground">
              {parent}
            </span>
          ) : null
        }
      >
        <span title={workspace.path} className="min-w-0 truncate">
          {workspace.name}
        </span>
      </InspectorRow>
      {git === 'none' ? (
        <InspectorRow icon={<BranchIcon />} className="text-muted-foreground">
          Not a Git repository
        </InspectorRow>
      ) : (
        <>
          <InspectorRow
            icon={<BranchMark />}
            trailing={view.worktree ? <span className="shrink-0 text-xs text-muted-foreground">Worktree</span> : null}
          >
            <span title={git.branch} className="min-w-0 truncate">
              <span className="sr-only">Branch </span>
              {git.branch}
            </span>
          </InspectorRow>
          <ChangesRow view={view} onOpen={onOpenChanges} />
        </>
      )}
    </FloatingCard>
  )
}

/** The agent: its maker's mark and model, then how it may act and how full its context is. */
function AgentCard({ view }: { view: SessionDetailView }) {
  const ModeIcon = view.mode ? modeIcon[view.mode.icon] : undefined
  return (
    <FloatingCard label="Model">
      <div className="flex items-center gap-2 px-2 py-1">
        <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-muted text-foreground">
          <ProviderMark provider={view.provider} className="size-4 items-center justify-center" />
        </span>
        <span className="flex min-w-0 flex-col">
          <span className="truncate text-row font-medium text-foreground">{view.model}</span>
          <span className="truncate text-xs text-muted-foreground">{view.provider.name}</span>
        </span>
      </div>
      {view.mode && ModeIcon ? (
        <InspectorRow
          icon={<ModeIcon className={cn(view.mode.warning && 'text-status-warning')} />}
          className={cn(view.mode.warning && 'text-status-warning-text')}
        >
          <span className="min-w-0 truncate">{view.mode.label}</span>
        </InspectorRow>
      ) : null}
      <ContextRow view={view} />
    </FloatingCard>
  )
}

/** The running Turn's own roadmap, as the tray above the composer lists it when open. */
function TasksCard({ view }: { view: SessionDetailView }) {
  const list = view.taskList
  if (!list) return null
  const progress = taskProgress(list)
  return (
    <FloatingCard label={progress.label}>
      <h3 className="flex menu-label">
        <span className="flex-1">Tasks</span>
        <span className="tabular-nums">
          {progress.done} of {progress.total}
        </span>
      </h3>
      <ul className="flex flex-col gap-1 px-2 pt-0.5 pb-1 text-sm text-foreground">
        {list.tasks.map((task) => (
          <TaskRow key={task.id} task={task} />
        ))}
      </ul>
    </FloatingCard>
  )
}

/** Sessions this one delegated to, each as its sidebar row reads: maker, title, state, time. */
function ChildSessionsCard({ sessions, onOpen }: { sessions: ChildSessionView[]; onOpen?: (id: string) => void }) {
  return (
    <FloatingCard label="Child sessions" heading>
      {sessions.map((session) => {
        const body = (
          <>
            <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
              <ProviderMark provider={session.provider} className="size-4 items-center justify-center" />
            </span>
            <span className="min-w-0 flex-1 text-fade text-foreground">{session.title}</span>
            <SessionStateIcon state={session.state} />
            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{session.timeLabel}</span>
          </>
        )
        return onOpen ? (
          <RowButton key={session.id} variant="menu" onClick={() => onOpen(session.id)}>
            {body}
          </RowButton>
        ) : (
          <div key={session.id} className="menu-item select-text! text-foreground">
            {body}
          </div>
        )
      })}
    </FloatingCard>
  )
}

/** The folder that holds the workspace, short: "~/code", or its last folder when the path is long. */
function parentLabel(path: string) {
  const slash = path.lastIndexOf('/')
  if (slash <= 0) return undefined
  const parent = path.slice(0, slash)
  return parent.length <= 16 ? parent : `…/${parent.slice(parent.lastIndexOf('/') + 1)}`
}
