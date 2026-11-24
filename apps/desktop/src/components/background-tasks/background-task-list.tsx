import { Bot, ChevronRight, CircleAlert, MessageSquareText, Square, SquareTerminal } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { Spinner, WorkingRing } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import { kindLabel, runningSummary, taskStateLabel } from './background-task-wording'
import type { BackgroundTaskView } from './background-tasks-view'

type BackgroundTaskListProps = {
  tasks: BackgroundTaskView[]
  onExpandedChange?: (id: string, expanded: boolean) => void
  onStop?: (id: string) => void
  onStopAll?: () => void
  /** Scrolls the conversation to the tool call that started the task. */
  onShowInConversation?: (id: string) => void
}

const live = (task: BackgroundTaskView) => task.state !== 'ended'

/**
 * Pending design (GEN-250, D-62): what this Session's provider keeps running after a Turn,
 * running tasks above recently ended ones. A row opens to its output tail; Stop ends one
 * task, Stop all every running one.
 */
export function BackgroundTaskList({
  tasks,
  onExpandedChange,
  onStop,
  onStopAll,
  onShowInConversation
}: BackgroundTaskListProps) {
  const running = tasks.filter(live)
  const ended = tasks.filter((task) => !live(task))
  const stoppable = running.filter((task) => task.state !== 'stopping').length

  if (tasks.length === 0) {
    return (
      <div className="flex h-full min-h-40 flex-col items-center justify-center gap-1 px-6 text-center">
        <p className="text-row text-muted-foreground">No background tasks</p>
        <p className="text-xs text-muted-foreground">Commands and agents that keep running after a turn show here.</p>
      </div>
    )
  }

  const row = (task: BackgroundTaskView) => (
    <TaskRow
      key={task.id}
      task={task}
      onExpandedChange={onExpandedChange}
      onStop={onStop}
      onShowInConversation={onShowInConversation}
    />
  )

  return (
    <div data-slot="background-task-list" className="flex min-h-0 flex-1 flex-col">
      <div className="flex h-control-md shrink-0 items-center gap-2 border-b border-border pr-1.5 pl-3 text-xs text-muted-foreground">
        <span className="tabular-nums">{running.length ? runningSummary(running.length) : 'None running'}</span>
        <div className="flex-1" />
        {onStopAll && stoppable > 0 ? (
          <Button variant="ghost" size="xs" onClick={onStopAll}>
            <Square className="size-3 fill-current" />
            Stop all
          </Button>
        ) : null}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto py-1">
        {running.length ? (
          <ul aria-label="Running" className="flex flex-col">
            {running.map(row)}
          </ul>
        ) : null}
        {ended.length ? (
          <section aria-labelledby="background-tasks-ended" className="flex flex-col">
            <h3 id="background-tasks-ended" className="px-3 pt-3 pb-1 text-xs text-muted-foreground">
              Ended
            </h3>
            <ul className="flex flex-col">{ended.map(row)}</ul>
          </section>
        ) : null}
      </div>
    </div>
  )
}

function TaskRow({
  task,
  onExpandedChange,
  onStop,
  onShowInConversation
}: {
  task: BackgroundTaskView
  onExpandedChange?: (id: string, expanded: boolean) => void
  onStop?: (id: string) => void
  onShowInConversation?: (id: string) => void
}) {
  const Icon = task.kind === 'command' ? SquareTerminal : Bot
  const state = taskStateLabel(task)
  const failed = task.end?.reason === 'exited' && task.end.code !== undefined && task.end.code !== 0
  const outputId = `${task.id}-output`
  return (
    <li className="flex flex-col">
      <div className="flex items-center gap-0.5 pr-1.5 pl-1">
        <RowButton
          aria-expanded={!!task.expanded}
          aria-controls={task.expanded ? outputId : undefined}
          onClick={() => onExpandedChange?.(task.id, !task.expanded)}
          className="min-w-0 flex-1 items-start gap-2 px-2 py-1.5"
        >
          <ChevronRight
            aria-hidden="true"
            className={cn(
              'mt-0.5 size-3.5 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none',
              task.expanded && 'rotate-90'
            )}
          />
          <Icon aria-label={kindLabel[task.kind]} className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span
              title={task.label}
              className={cn(
                'truncate text-foreground',
                task.kind === 'command' ? 'font-mono text-xs leading-5' : 'text-row'
              )}
            >
              {task.label}
            </span>
            <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
              {task.state === 'running' ? <WorkingRing /> : null}
              {task.state === 'stopping' ? <Spinner className="size-3" /> : null}
              {task.state === 'stop-unconfirmed' ? (
                <CircleAlert aria-hidden="true" className="size-3 shrink-0 text-status-warning" />
              ) : null}
              <span
                className={cn(
                  'shrink-0',
                  failed && 'text-destructive',
                  task.state === 'stop-unconfirmed' && 'text-status-warning-text'
                )}
              >
                {state}
              </span>
              <span aria-hidden="true">·</span>
              <span className="truncate">
                {task.state === 'ended' ? `Ran ${task.elapsed}` : task.elapsed}
                {task.ended ? `, ${task.ended}` : ''}
              </span>
            </span>
          </span>
        </RowButton>
        {onShowInConversation ? (
          <IconButton
            size="xs"
            label="Show in conversation"
            onClick={() => onShowInConversation(task.id)}
            className="text-muted-foreground"
          >
            <MessageSquareText />
          </IconButton>
        ) : null}
        {onStop && (task.state === 'running' || task.state === 'stop-unconfirmed') ? (
          <IconButton
            size="xs"
            label={task.state === 'stop-unconfirmed' ? 'Stop again' : 'Stop'}
            onClick={() => onStop(task.id)}
            className="text-muted-foreground"
          >
            <Square className="size-3 fill-current" />
          </IconButton>
        ) : null}
      </div>
      {task.expanded ? <TaskOutput id={outputId} task={task} /> : null}
    </li>
  )
}

/** The bounded output tail, in a well, newest at the foot. */
function TaskOutput({ id, task }: { id: string; task: BackgroundTaskView }) {
  const output = task.output
  if (!output || output.kind === 'none') {
    return (
      <p id={id} className="mr-3 mb-2 ml-12 text-xs text-muted-foreground">
        {output?.note ?? 'No output.'}
      </p>
    )
  }
  return (
    <div
      id={id}
      role="log"
      aria-label={`Output of ${task.label}`}
      tabIndex={0}
      className="surface-inset mr-3 mb-2 ml-12 max-h-60 overflow-auto px-3 py-2 focus-ring"
    >
      {output.dropped ? (
        <p className="pb-1 text-xs text-muted-foreground">Earlier output dropped ({output.dropped})</p>
      ) : null}
      <pre className="font-mono text-chat-code break-all whitespace-pre-wrap text-chat-code-foreground">
        {output.text}
      </pre>
    </div>
  )
}
