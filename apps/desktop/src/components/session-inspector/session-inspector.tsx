import { ComputerMark, connectionLabel, type SessionComputer } from '@/components/remote/session-computer'
import { useLocalHistory, type LocalHistory } from './local-history'
import { Checkbox } from '@/components/ui/checkbox'
import { changedFilesSummary } from '@/components/side-panel/panel-tool-wording'
import {
  ArrowRotateCwIcon,
  ChatsIcon,
  FileDocumentIcon,
  CopyIcon,
  BranchIcon,
  CompareIcon,
  FolderGit2Icon,
  FolderIcon,
  SettingsSliderIcon,
  ChevronRightMdIcon,
  StopCircleIcon
} from '@/components/ui/icons'
import { SentImage } from '@/components/attachments/attachment-details'
import type { AttachmentDetailView } from '@/components/attachments/attachment-view'
import { useContext, useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react'
import { ClipboardWriter, CopyButton } from '@/components/session-timeline/copy-button'
import { ContextRingMark } from '@/components/composer/context-usage-ring'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { ChildWorkStack } from '@/components/session-timeline/child-work-row'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { subagentCountsLabel } from '@/components/session-timeline/child-work-wording'
import type { InspectorTaskView, SessionInspectorView } from './session-inspector-view'

const CRITICAL = 0.9

type AttachmentPage = {
  total: number
  entries: Array<{
    detail: AttachmentDetailView
    thumbnail?: (show: (url: string) => void) => () => void
    inspect: () => void
  }>
}
type LoadAttachments = (offset: number) => Promise<AttachmentPage>

type SessionInspectorProps = {
  localHistory?: LocalHistory
  view: SessionInspectorView
  /** The computer the Session runs on, where the app knows its computers. */
  computer?: SessionComputer
  loadAttachments?: LoadAttachments
  attachmentRevision?: string
  open?: boolean
  onOpenChange?: (open: boolean) => void
  sideChat?: { preview?: string; status: string; open: () => void }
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
  computer,
  localHistory,
  loadAttachments,
  attachmentRevision,
  open,
  onOpenChange,
  sideChat,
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
  const sync = useLocalHistory(view.resumeCommand && !running ? localHistory : undefined)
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
            <SettingsSliderIcon />
          )}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label="Session details"
        className="flex max-h-(--radix-popover-content-available-height) w-82 max-w-(--radix-popover-content-available-width) flex-col gap-2 overflow-y-auto p-2"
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
        <section aria-label="Workspace">
          <h3 className="px-2 pt-1 pb-1 text-xs font-medium text-muted-foreground">
            {view.workspace.git === 'none' ? 'Workspace' : 'Changes'}
          </h3>
          {view.workspace.git !== 'none' &&
          'files' in view.changes &&
          (view.changes.files > 0 || view.changes.truncated) ? (
            <Changes view={view} branchControl={branchControl} onOpen={onOpenChanges} />
          ) : (
            <>
              <Workspace view={view} branchControl={branchControl} worktreeRow={worktreeRow} />
              {view.workspace.git !== 'none' && (
                <Row icon={<CompareIcon />} className="text-muted-foreground">
                  {'files' in view.changes
                    ? 'No changes'
                    : view.changes.pending
                      ? 'Reading changes…'
                      : 'Changes unavailable'}
                </Row>
              )}
            </>
          )}
        </section>
        {computer && (
          <Section label="Environment">
            <Environment computer={computer} />
          </Section>
        )}
        {loadAttachments && <Attachments key={attachmentRevision} load={loadAttachments} />}
        {sideChat && (
          <Section label="Side chat">
            <RowButton
              className="min-h-control-lg h-auto px-2 py-1 text-row"
              aria-label={`Open Side chat, ${sideChat.status}`}
              onClick={sideChat.open}
            >
              <ChatsIcon className="size-4 shrink-0 text-muted-foreground" />
              <span className="line-clamp-2 min-w-0 flex-1 wrap-anywhere whitespace-normal">
                {sideChat.preview || sideChat.status}
              </span>
              {sideChat.preview && <span className="shrink-0 text-xs text-muted-foreground">{sideChat.status}</span>}
              <ChevronRightMdIcon className="size-4 shrink-0 text-muted-foreground" />
            </RowButton>
          </Section>
        )}
        {view.subagents && (
          <Section label="Subagents">
            <Subagents counts={view.subagents} onOpen={onOpenSubagents} />
          </Section>
        )}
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
          <Row icon={<ProviderMark provider={view.provider} />}>
            <span className="wrap-anywhere whitespace-normal">
              {view.provider.name} · {view.model}
            </span>
          </Row>
          <Context view={view} />
        </Section>
        {sync && (
          <Section label="Local history">
            <RowButton variant="menu" disabled={sync.busy || sync.attached} onClick={sync.refresh}>
              <ArrowRotateCwIcon /> {sync.busy ? 'Checking history…' : 'Check for new messages'}
            </RowButton>
            <label className="flex items-center gap-2 px-2 py-1 text-row">
              <Checkbox checked={sync.enabled} onCheckedChange={(value) => sync.toggle(value === true)} />
              Check when I return to this session
            </label>
            <p
              role="status"
              className={cn(
                'px-2 py-1 text-xs wrap-anywhere',
                sync.error ? 'text-chat-warning' : 'text-muted-foreground'
              )}
            >
              {sync.message ||
                (sync.attached
                  ? 'Checks resume after the provider disconnects.'
                  : 'Adds matching local messages here without running the provider.')}
            </p>
          </Section>
        )}
        {view.resumeCommand && !running ? (
          <SessionExport key={view.resumeCommand.command} {...view.resumeCommand} view={view} />
        ) : null}
      </PopoverContent>
    </Popover>
  )
}

/** The computer the Session runs on. A healthy connection goes without saying. */
function Environment({ computer }: { computer: SessionComputer }) {
  const state = connectionLabel[computer.connection]
  return (
    <Row
      icon={<ComputerMark computer={computer} className="size-4" />}
      trailing={
        <span role="status" className="shrink-0 text-xs text-muted-foreground">
          {state ?? (computer.remote || computer.name === 'This computer' ? '' : 'This computer')}
        </span>
      }
    >
      <bdi title={computer.name} className="min-w-0 truncate">
        {computer.name}
      </bdi>
    </Row>
  )
}

/** Each section after the first starts under a hairline, as a menu's groups do. */
function Section({ label, count, children }: { label: string; count?: number; children: ReactNode }) {
  return (
    <section aria-label={label} className="flex shrink-0 flex-col">
      <h3 className="flex items-center justify-between border-t px-2 pt-3 pb-1 text-xs font-medium text-muted-foreground">
        {label}
        {count !== undefined && <span className="tabular-nums">{count}</span>}
      </h3>
      {children}
    </section>
  )
}

function Attachments({ load }: { load: LoadAttachments }) {
  const [page, setPage] = useState<AttachmentPage & { next: number }>()
  const [offset, setOffset] = useState(0)
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const read = useEffectEvent(load)
  useEffect(() => {
    let active = true
    void read(offset).then(
      (result) => {
        if (active)
          setPage((previous) => {
            const entries = new Map(previous?.entries.map((entry) => [entry.detail.id, entry]))
            for (const entry of result.entries) entries.set(entry.detail.id, entry)
            // The offset counts source rows, including overlap with a previous page.
            const next = result.entries.length ? offset + result.entries.length : result.total
            return { total: result.total, entries: [...entries.values()], next }
          })
      },
      () => {
        if (active) setFailed(true)
      }
    )
    return () => {
      active = false
    }
  }, [offset, attempt])
  if (!failed && !page?.total) return null
  return (
    <Section label="Attachments" count={page?.total}>
      <div className="max-h-36 overflow-y-auto">
        {page?.entries.map(({ detail, thumbnail, inspect }) => (
          <RowButton key={detail.id} variant="menu" aria-label={`Inspect ${detail.name}`} onClick={inspect}>
            {detail.kind === 'image' ? (
              <SentImage compact item={detail} onThumbnail={thumbnail && ((_, show) => thumbnail(show))} />
            ) : (
              <FileDocumentIcon className="size-4 shrink-0 text-muted-foreground" />
            )}
            <span className="min-w-0 flex-1 truncate" title={detail.name}>
              {detail.name}
            </span>
            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{detail.sizeLabel}</span>
          </RowButton>
        ))}
        {failed ? (
          <RowButton
            variant="menu"
            onClick={() => {
              setFailed(false)
              setAttempt(attempt + 1)
            }}
          >
            Couldn’t load attachments. Retry
          </RowButton>
        ) : (
          page &&
          page.next < page.total && (
            <RowButton variant="menu" disabled={offset === page.next} onClick={() => setOffset(page.next)}>
              Show more
            </RowButton>
          )
        )}
      </div>
    </Section>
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

function Changes({
  view,
  branchControl,
  onOpen
}: {
  view: SessionInspectorView
  branchControl?: ReactNode
  onOpen?: () => void
}) {
  const { workspace, changes } = view
  if (!('files' in changes) || workspace.git === 'none') return null
  const { files, additions, deletions } = changes
  const Mark = workspace.worktree ? FolderGit2Icon : BranchIcon
  return (
    <div className="relative flex h-control-lg items-center gap-1.5 px-2 text-row">
      <Mark className="size-4 shrink-0" />
      <span title={workspace.path} className="min-w-0 truncate">
        {workspace.name}
      </span>
      <span className="shrink-0">·</span>
      {branchControl ? (
        <span className="relative z-10 flex min-w-0">{branchControl}</span>
      ) : (
        <span className="min-w-0 truncate" title={workspace.git.branch}>
          {workspace.git.branch}
        </span>
      )}
      <RowButton
        disabled={!onOpen}
        aria-label={`Open Changes, ${changedFilesSummary(files, changes.truncated)}`}
        onClick={onOpen}
        className="ml-auto h-full w-auto shrink-0 before:absolute before:inset-0 before:rounded-md hover:bg-transparent hover:before:bg-accent"
      >
        {additions !== undefined && deletions !== undefined ? (
          <ChangeCounts additions={additions} deletions={deletions} />
        ) : (
          changedFilesSummary(files, changes.truncated)
        )}
      </RowButton>
    </div>
  )
}

function Subagents({
  counts,
  onOpen
}: {
  counts: NonNullable<SessionInspectorView['subagents']>
  onOpen?: () => void
}) {
  const label = subagentCountsLabel(counts)
  const marks = counts.providers?.map((provider) => <ProviderMark provider={provider} />) ?? []
  return (
    <RowButton
      className="h-control-lg px-2 text-row"
      aria-label={`Open Subagents, ${label}`}
      disabled={!onOpen}
      onClick={onOpen}
    >
      <ChildWorkStack marks={marks} state={counts.active ? 'running' : 'done'} />
      {label}
      <ChevronRightMdIcon className="ml-auto size-4 text-muted-foreground" />
    </RowButton>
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
        <span title={task.command} className="min-w-0 flex-1 truncate text-foreground">
          {task.label}
        </span>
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
        <span className="text-right text-xs text-muted-foreground tabular-nums">
          {usage.windowLabel ? `${usage.usedLabel} of ${usage.windowLabel}` : usage.usedLabel}
          {usage.estimated ? ' (estimated)' : ''}
        </span>
      }
    >
      <span className={cn('tabular-nums', critical && 'text-destructive')}>{percent}% context used</span>
    </Row>
  )
}

const tasksLabel = (n: number) => (n === 1 ? '1 background task' : `${n} background tasks`)

const stayOpen = (event: Event) => event.preventDefault()
const subagentsRunningLabel = (n: number) => (n === 1 ? '1 subagent running' : `${n} subagents running`)

function SessionExport({
  command,
  automatic,
  view
}: {
  command: string
  automatic: boolean
  view: SessionInspectorView
}) {
  const writeText = useContext(ClipboardWriter)
  const [message, setMessage] = useState('')
  return (
    <Section label="Export session">
      <p className="px-2 py-1 text-xs text-muted-foreground">
        {automatic
          ? 'Quit ByteBite, then paste into Terminal. The command uses the original folder and profile.'
          : 'Quit ByteBite and run in the original folder with the same profile.'}
      </p>
      {!automatic && (
        <>
          <ExportPath label="Working folder" path={view.workspace.path} />
          {view.profileHome ? (
            <ExportPath
              label={view.provider.name === 'Claude' ? 'CLAUDE_CONFIG_DIR' : 'CODEX_HOME'}
              path={view.profileHome}
            />
          ) : (
            <p className="px-2 text-xs text-chat-warning">
              Profile folder unknown. Check the original profile before resuming.
            </p>
          )}
        </>
      )}
      <RowButton
        variant="menu"
        onClick={async () => {
          try {
            await writeText(command)
            setMessage('Resume command copied')
          } catch {
            setMessage('Copy failed. Select the command below.')
          }
        }}
      >
        <CopyIcon /> Copy resume command
      </RowButton>
      <p role="status" className="px-2 text-xs text-muted-foreground">
        {message}
      </p>
      <code className="px-2 py-1 text-xs wrap-anywhere select-text">{command}</code>
    </Section>
  )
}

function ExportPath({ label, path }: { label: string; path: string }) {
  return (
    <div className="flex items-center gap-2 px-2 py-1 text-xs">
      <div className="min-w-0 flex-1">
        <p className="text-muted-foreground">{label}</p>
        <code className="wrap-anywhere select-text">{path}</code>
      </div>
      <CopyButton label={'Copy ' + label} text={path} />
    </div>
  )
}
