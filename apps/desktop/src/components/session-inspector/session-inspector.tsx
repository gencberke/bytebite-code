import {
  BranchIcon,
  CompareIcon,
  FolderGit2Icon,
  FolderIcon,
  InfoIcon,
  RobotIcon,
  StopCircleIcon
} from '@/components/ui/icons'
import { useRef, useState, type ReactNode } from 'react'
import { ContextRingMark } from '@/components/composer/context-usage-ring'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { subagentCountsLabel } from '@/components/session-timeline/child-work-wording'
import type { InspectorTaskView, SessionInspectorView } from './session-inspector-view'

const CRITICAL = 0.9

type SessionInspectorProps = {
  view: SessionInspectorView
  open?: boolean
  onOpenChange?: (open: boolean) => void
  onOpenChanges?: () => void
  /** Opens the side panel's Subagents tab on its list (GEN-308). */
  onOpenSubagents?: () => void
  /** Supplies the disclosure after its Turn has loaded, or reports an unavailable row. */
  onShowTask?: (id: string, finish: (disclosure?: HTMLButtonElement) => void) => void
  onStopTask?: (id: string) => void
  /**
   * The branch as a control that switches it (`BranchPicker`), in place of the branch's name. An
   * open Session's composer holds no folder or branch of its own (GEN-290), so they are here.
   */
  branchControl?: ReactNode
  /**
   * Pending (GEN-74): how a Session in a worktree shows it. `inline`, recommended: the worktree's
   * mark and folder with the branch on one row. `twoLines`: the folder, then "Worktree" and the branch.
   */
  worktreeRow?: 'inline' | 'twoLines'
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * The Session at a glance, from the window bar's end, after the
 * Codex app's popover (owner reference, 2026-11-24): short sections of single rows, each a quiet
 * glyph, its text and a quiet value at its end. It is where a Session's background tasks are
 * listed; while one runs, the trigger carries the ring, so the state shows without opening it.
 * Rows open nothing here: Changes opens its tab, a task scrolls to its row in the conversation.
 */
export function SessionInspector({
  view,
  open,
  onOpenChange,
  onOpenChanges,
  onOpenSubagents,
  onShowTask,
  onStopTask,
  branchControl,
  worktreeRow = 'inline',
  defaultOpen
}: SessionInspectorProps) {
  const taskDisclosure = useRef<HTMLButtonElement | undefined>(undefined)
  const [taskMessage, setTaskMessage] = useState<string>()
  const tasks = view.tasks.live.length
  const outliving = view.subagents?.afterTurn ?? 0
  // A subagent running after its Turn lights the trigger too, named as a subagent (owner, 2026-12-06).
  const running = tasks + outliving
  const runningLabel = [tasks ? tasksLabel(tasks) : '', outliving ? subagentsRunningLabel(outliving) : '']
    .filter(Boolean)
    .join(', ')
  return (
    <Popover
      open={open}
      onOpenChange={(value) => {
        setTaskMessage(undefined)
        onOpenChange?.(value)
      }}
      defaultOpen={defaultOpen}
    >
      <PopoverTrigger asChild>
        <IconButton
          label={running ? `Session details, ${runningLabel}` : 'Session details'}
          tooltip="Session details"
          className={cn('text-muted-foreground', running && 'w-auto gap-1.5 px-2 tabular-nums')}
        >
          {running ? (
            <>
              <BackgroundTaskMark />
              <span aria-hidden="true">{running}</span>
            </>
          ) : (
            <InfoIcon />
          )}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label="Session details"
        className="flex w-72 flex-col p-1"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        // A fixture shows the popover at rest; opened from the keyboard, focus moves into it.
        onCloseAutoFocus={(event) => {
          const disclosure = taskDisclosure.current
          taskDisclosure.current = undefined
          if (!disclosure?.isConnected) return
          event.preventDefault()
          disclosure.focus({ preventScroll: true })
        }}
        onOpenAutoFocus={defaultOpen ? stayOpen : undefined}
      >
        <Section label="Workspace">
          <Workspace view={view} branchControl={branchControl} worktreeRow={worktreeRow} />
          {view.workspace.git === 'none' ? null : <Changes view={view} onOpen={onOpenChanges} />}
          {view.subagents ? <Subagents counts={view.subagents} onOpen={onOpenSubagents} /> : null}
        </Section>
        {tasks || view.tasks.ended ? (
          <Section label="Background tasks">
            {view.tasks.live.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                onShow={
                  onShowTask &&
                  (() => {
                    setTaskMessage('Finding the task in the conversation…')
                    onShowTask(task.id, (disclosure) => {
                      if (!disclosure) {
                        setTaskMessage('This task could not be found in the conversation.')
                        return
                      }
                      setTaskMessage(undefined)
                      taskDisclosure.current = disclosure
                      onOpenChange?.(false)
                    })
                  })
                }
                onStop={onStopTask ? () => onStopTask(task.id) : undefined}
              />
            ))}
            {taskMessage ? (
              <p role="status" className="px-2 py-1 text-xs text-muted-foreground">
                {taskMessage}
              </p>
            ) : null}
            {view.tasks.ended ? (
              <Row icon={null} className="text-muted-foreground">
                {view.tasks.ended} ended
              </Row>
            ) : null}
          </Section>
        ) : null}
        <Section label="Model">
          <Row icon={<ProviderMark provider={view.provider} className="size-4 items-center justify-center" />}>
            <span className="min-w-0 truncate">{view.model}</span>
          </Row>
          <Context view={view} />
        </Section>
      </PopoverContent>
    </Popover>
  )
}

/** Each section after the first starts under a hairline, as a menu's groups do. */
function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section
      aria-label={label}
      className="flex flex-col not-first:mt-1 not-first:border-t not-first:border-border not-first:pt-1"
    >
      <h3 className="menu-label">{label}</h3>
      {children}
    </section>
  )
}

/** A static row in a menu's shape: one quiet glyph (or its empty column), the text, a value. */
function Row({
  icon,
  trailing,
  className,
  children
}: {
  icon: ReactNode
  trailing?: ReactNode
  className?: string
  children: ReactNode
}) {
  return (
    <div className={cn('menu-item select-text! text-foreground', className)}>
      <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">{icon}</span>
      <span className="flex min-w-0 flex-1 items-center gap-1.5">{children}</span>
      {trailing}
    </div>
  )
}

/** The folder and its branch; with a branch control, the folder's glyph leads and the control carries the branch's. */
function Workspace({
  view,
  branchControl,
  worktreeRow
}: {
  view: SessionInspectorView
  branchControl?: ReactNode
  worktreeRow: 'inline' | 'twoLines'
}) {
  const { workspace } = view
  const git = workspace.git
  const control = git === 'none' ? undefined : branchControl
  if (workspace.unavailable)
    return (
      <Row icon={<FolderGit2Icon />} className="text-muted-foreground">
        <span title={workspace.path} className="min-w-0 truncate">
          {workspace.unavailable}
        </span>
      </Row>
    )
  if (workspace.worktree && worktreeRow === 'twoLines')
    return (
      <>
        <Row icon={<FolderIcon />}>
          <span title={workspace.path} className="max-w-full truncate">
            {workspace.name}
          </span>
        </Row>
        <Row icon={<FolderGit2Icon />}>
          <span className="shrink-0 text-muted-foreground">Worktree</span>
          {git === 'none'
            ? null
            : (control ?? (
                <span title={git.branch} className="min-w-0 truncate text-muted-foreground">
                  {git.branch}
                </span>
              ))}
        </Row>
      </>
    )
  return (
    <Row
      icon={workspace.worktree ? <FolderGit2Icon /> : git === 'none' || control ? <FolderIcon /> : <BranchIcon />}
      trailing={git === 'none' ? <span className="shrink-0 text-xs text-muted-foreground">No Git</span> : null}
    >
      {/* A worktree's generated folder name is long; it gives way so its branch stays in view. */}
      <span title={workspace.path} className={workspace.worktree ? 'min-w-0 truncate' : 'max-w-full shrink-0 truncate'}>
        {workspace.name}
      </span>
      {git === 'none' ? null : workspace.worktree && control ? (
        // The worktree's branch ends where the values below it do: the ghost button's own inset pulled back.
        <span className="-mr-1.5 ml-auto flex min-w-0 shrink-0">{control}</span>
      ) : (
        (control ?? (
          <span title={git.branch} className="min-w-0 truncate text-muted-foreground">
            <span className="sr-only">on branch </span>
            {git.branch}
          </span>
        ))
      )}
    </Row>
  )
}

function Changes({ view, onOpen }: { view: SessionInspectorView; onOpen?: () => void }) {
  if (!('files' in view.changes)) {
    return (
      <Row icon={<CompareIcon />} className="text-muted-foreground">
        {view.changes.pending ? 'Reading changes…' : 'Changes unavailable'}
      </Row>
    )
  }
  const { files, additions, deletions } = view.changes
  const counts =
    additions !== undefined && deletions !== undefined ? (
      <ChangeCounts additions={additions} deletions={deletions} />
    ) : null
  if (files === 0) {
    return (
      <Row icon={<CompareIcon />} className="text-muted-foreground">
        No changes
      </Row>
    )
  }
  const body = (
    <>
      <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
        <CompareIcon />
      </span>
      <span className="min-w-0 flex-1 truncate tabular-nums">{filesLabel(files)}</span>
      {counts}
    </>
  )
  return onOpen ? (
    <RowButton variant="menu" aria-label={`Open Changes, ${filesLabel(files)}`} onClick={onOpen}>
      {body}
    </RowButton>
  ) : (
    <div className="menu-item select-text! text-foreground">{body}</div>
  )
}

/** The Session's subagents with how many still run, opening their tab as Changes opens its own. */
function Subagents({ counts, onOpen }: { counts: { active: number; done: number }; onOpen?: () => void }) {
  const label = subagentCountsLabel(counts)
  const body = (
    <>
      <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
        <RobotIcon />
      </span>
      <span className="min-w-0 flex-1 truncate">Subagents</span>
      <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{label}</span>
    </>
  )
  return onOpen ? (
    <RowButton variant="menu" aria-label={`Open Subagents, ${label}`} onClick={onOpen}>
      {body}
    </RowButton>
  ) : (
    <div className="menu-item select-text! text-foreground">{body}</div>
  )
}

/**
 * A task that still runs: the ring, its label, its time. The row scrolls the conversation to the
 * task; Stop takes the time's place on hover and keyboard focus, as on the conversation's row.
 */
function TaskRow({ task, onShow, onStop }: { task: InspectorTaskView; onShow?: () => void; onStop?: () => void }) {
  const canStop = !!onStop && (task.state === 'running' || !!task.stopUnconfirmed)
  const meta = task.state === 'running' ? task.elapsedLabel : task.stopUnconfirmed ? 'stop not confirmed' : 'stopping'
  const spoken = task.state === 'running' ? `running ${meta}` : meta
  return (
    <div className="group/task relative flex items-center">
      <RowButton
        variant="menu"
        aria-label={`${task.label}, ${spoken}. Show in the conversation`}
        onClick={onShow}
        className="min-w-0 flex-1"
      >
        <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">
          <BackgroundTaskMark />
        </span>
        <span className="min-w-0 flex-1 truncate text-foreground">{task.label}</span>
        <span
          className={cn(
            'shrink-0 text-xs text-muted-foreground tabular-nums',
            canStop && 'can-hover:group-hover/task:invisible can-hover:group-has-[:focus-visible]/task:invisible'
          )}
        >
          {meta}
        </span>
      </RowButton>
      {canStop ? (
        <IconButton
          size="xs"
          side="left"
          label={`Stop ${task.label}`}
          tooltip="Stop"
          onClick={onStop}
          className="text-muted-foreground can-hover:absolute can-hover:right-2 can-hover:opacity-0 can-hover:group-hover/task:opacity-100 can-hover:group-has-[:focus-visible]/task:opacity-100"
        >
          <StopCircleIcon />
        </IconButton>
      ) : null}
    </div>
  )
}

/** The composer's context language: its ring and the percent, the tokens as the value. */
function Context({ view }: { view: SessionInspectorView }) {
  const usage = view.context
  const fraction = usage?.fraction === undefined ? undefined : Math.min(Math.max(usage.fraction, 0), 1)
  if (!usage || fraction === undefined) {
    return (
      <Row icon={<ContextRingMark fraction={0} />} className="text-muted-foreground">
        {usage ? `${usage.usedLabel} tokens, window size not reported` : 'Context not reported yet'}
      </Row>
    )
  }
  const critical = fraction >= CRITICAL
  const percent = Math.round(fraction * 100)
  return (
    <Row
      icon={<ContextRingMark fraction={fraction} className={cn(critical && 'text-destructive')} />}
      trailing={
        <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
          {usage.windowLabel ? `${usage.usedLabel} of ${usage.windowLabel}` : usage.usedLabel}
          {usage.estimated ? ' (estimated)' : ''}
        </span>
      }
    >
      <span className={cn('tabular-nums', critical && 'text-destructive')}>{percent}% context used</span>
    </Row>
  )
}

const filesLabel = (files: number) => (files === 1 ? '1 file' : `${files} files`)
const tasksLabel = (n: number) => (n === 1 ? '1 background task' : `${n} background tasks`)

const stayOpen = (event: Event) => event.preventDefault()
const subagentsRunningLabel = (n: number) => (n === 1 ? '1 subagent running' : `${n} subagents running`)
