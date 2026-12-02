// The Session's at-a-glance rows, shared by the window bar's popover (`SessionInspector`) and the
// floating layout's detail cards (`SessionDetail`, pending GEN-289): one row logic, two hosts.
import { CompareIcon, StopCircleIcon } from '@/components/ui/icons'
import { useState, type ReactNode } from 'react'
import { ContextRingMark } from '@/components/composer/context-usage-ring'
import { BackgroundTaskMark } from '@/components/session-timeline/background-task-row'
import { ChangeCounts } from '@/components/session-timeline/change-counts'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { InspectorTaskView, SessionInspectorView } from './session-inspector-view'

const CRITICAL = 0.9

/** A static row in a menu's shape: one quiet glyph (or its empty column), the text, a value. */
export function InspectorRow({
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

/** The workspace's uncommitted changes; the row opens Changes when the host can. */
export function ChangesRow({ view, onOpen }: { view: SessionInspectorView; onOpen?: () => void }) {
  if (!('files' in view.changes)) {
    return (
      <InspectorRow icon={<CompareIcon />} className="text-muted-foreground">
        {view.changes.pending ? 'Reading changes…' : 'Changes unavailable'}
      </InspectorRow>
    )
  }
  const { files, additions, deletions } = view.changes
  const counts =
    additions !== undefined && deletions !== undefined ? (
      <ChangeCounts additions={additions} deletions={deletions} />
    ) : null
  if (files === 0) {
    return (
      <InspectorRow icon={<CompareIcon />} className="text-muted-foreground">
        No changes
      </InspectorRow>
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

/**
 * The Session's background tasks: each live one, a status line while one is being found in the
 * conversation, and how many ended. Showing a task asks the host for its disclosure in the
 * conversation; `onFound` receives it once its Turn has loaded.
 */
export function BackgroundTaskRows({
  tasks,
  onShowTask,
  onStopTask,
  onFound
}: {
  tasks: SessionInspectorView['tasks']
  /** Supplies the disclosure after its Turn has loaded, or reports an unavailable row. */
  onShowTask?: (id: string, finish: (disclosure?: HTMLButtonElement) => void) => void
  onStopTask?: (id: string) => void
  onFound: (disclosure: HTMLButtonElement) => void
}) {
  const [message, setMessage] = useState<string>()
  return (
    <>
      {tasks.live.map((task) => (
        <TaskRow
          key={task.id}
          task={task}
          onShow={
            onShowTask &&
            (() => {
              setMessage('Finding the task in the conversation…')
              onShowTask(task.id, (disclosure) => {
                if (!disclosure) {
                  setMessage('This task could not be found in the conversation.')
                  return
                }
                setMessage(undefined)
                onFound(disclosure)
              })
            })
          }
          onStop={onStopTask ? () => onStopTask(task.id) : undefined}
        />
      ))}
      {message ? (
        <p role="status" className="px-2 py-1 text-xs text-muted-foreground">
          {message}
        </p>
      ) : null}
      {tasks.ended ? (
        <InspectorRow icon={null} className="text-muted-foreground">
          {tasks.ended} ended
        </InspectorRow>
      ) : null}
    </>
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
export function ContextRow({ view }: { view: SessionInspectorView }) {
  const usage = view.context
  const fraction = usage?.fraction === undefined ? undefined : Math.min(Math.max(usage.fraction, 0), 1)
  if (!usage || fraction === undefined) {
    return (
      <InspectorRow icon={<ContextRingMark fraction={0} />} className="text-muted-foreground">
        {usage ? `${usage.usedLabel} tokens, window size not reported` : 'Context not reported yet'}
      </InspectorRow>
    )
  }
  const critical = fraction >= CRITICAL
  const percent = Math.round(fraction * 100)
  return (
    <InspectorRow
      icon={<ContextRingMark fraction={fraction} className={cn(critical && 'text-destructive')} />}
      trailing={
        <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
          {usage.windowLabel ? `${usage.usedLabel} of ${usage.windowLabel}` : usage.usedLabel}
          {usage.estimated ? ' (estimated)' : ''}
        </span>
      }
    >
      <span className={cn('tabular-nums', critical && 'text-destructive')}>{percent}% context used</span>
    </InspectorRow>
  )
}

export const filesLabel = (files: number) => (files === 1 ? '1 file' : `${files} files`)
