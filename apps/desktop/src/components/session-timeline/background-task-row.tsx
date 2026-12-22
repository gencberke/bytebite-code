import { RobotIcon, StopCircleIcon, TerminalIcon, ToolsIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ActivityMark } from '@/components/ui/activity-mark'
import { cn } from '@/lib/class-names'
import type { BackgroundTaskEndView, BackgroundTaskView } from './background-task-view'
import {
  backgroundTaskEndFailed,
  backgroundTaskEndLabel,
  backgroundTaskEndPhrase,
  backgroundTaskVerb
} from './background-task-wording'
import { DisclosureRow } from './disclosure-row'
import { useFold } from './timeline-detail'
import { ToolDetailContent } from './tool-line'

const kindIcon = { command: TerminalIcon, agent: RobotIcon, other: ToolsIcon } satisfies Record<
  BackgroundTaskView['kind'],
  typeof ToolsIcon
>

/**
 * The mark of a background task that still runs: the app's one working mark, the stationary
 * ring, in the text step around it rather than the working color, which stays the
 * agent's own. The same mark shows in the sidebar row and on the Session popover's trigger.
 */
export function BackgroundTaskMark({ className }: { className?: string }) {
  return <ActivityMark state="background" className={className} />
}

/** Quiet meta at the row's end, as a tool row's exit code and duration. */
function TaskMeta({ task, className }: { task: BackgroundTaskView; className?: string }) {
  const parts: ReactNode[] =
    task.state === 'running'
      ? ['running', task.elapsedLabel]
      : task.state === 'stopping'
        ? [task.stopUnconfirmed ? 'stop not confirmed' : 'stopping']
        : [
            task.end ? (
              <span className={cn(backgroundTaskEndFailed(task.end) && 'text-destructive')}>
                {backgroundTaskEndLabel(task.end, task.kind)}
              </span>
            ) : null,
            task.elapsedLabel
          ]
  return (
    <span className={cn('flex shrink-0 items-center gap-2 text-xs tabular-nums', className)}>
      {parts.map((part, index) => (part ? <span key={index}>{part}</span> : null))}
    </span>
  )
}

/**
 * A background task's row: one leading mark (the ring while it runs, its kind once ended), the
 * muted verb, the label, then how it runs or how it ended. It opens to the command and the most
 * recent output in the approved well. Stop appears in the meta's place on hover and keyboard
 * focus; a stop the provider did not confirm can be sent again.
 */
export function BackgroundTaskRow({
  task,
  onStop,
  renderDetails,
  defaultExpanded = false
}: {
  task: BackgroundTaskView
  onStop: () => void
  renderDetails?: () => ReactNode
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const Icon = kindIcon[task.kind]
  const live = task.state !== 'ended'
  const canStop = task.state === 'running' || (task.state === 'stopping' && task.stopUnconfirmed)
  // With a pointer, Stop takes the meta's place while the row is hovered or has keyboard focus.
  const swap = canStop
    ? 'can-hover:group-hover/task:invisible can-hover:group-has-[:focus-visible]/task:invisible'
    : undefined
  return (
    <div data-slot="background-task-row" data-background-task-id={task.id} className="flex flex-col">
      <div className="group/task relative flex min-w-0 items-center">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={live ? <BackgroundTaskMark /> : <Icon aria-hidden="true" className="size-3.5" />}
          trailing={<TaskMeta task={task} className={swap} />}
          className="min-w-0 flex-1"
        >
          <span className="shrink-0">{backgroundTaskVerb(task)}</span>
          <span title={task.command} className="min-w-0 truncate text-chat-foreground">
            {task.label}
          </span>
        </DisclosureRow>
        {canStop ? (
          <IconButton
            size="xs"
            side="top"
            label={`Stop ${task.label}`}
            tooltip="Stop"
            onClick={onStop}
            className="text-chat-foreground-faint can-hover:absolute can-hover:right-6 can-hover:opacity-0 can-hover:group-hover/task:opacity-100 can-hover:group-has-[:focus-visible]/task:opacity-100"
          >
            <StopCircleIcon />
          </IconButton>
        ) : null}
      </div>
      {expanded ? (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-2">
          {renderDetails ? (
            renderDetails()
          ) : (
            <BackgroundTaskDetails
              command={task.command}
              output={task.outputTail}
              outputDroppedBytes={task.outputDroppedBytes}
              end={task.end}
            />
          )}
        </div>
      ) : null}
    </div>
  )
}

/**
 * The line that says a task ended: "npm run dev exited with code 1 after 6m 19s". It stands in
 * the conversation where the task ended, and first in a Turn the provider began because of it,
 * where the user's message would be. Only an exit code takes the destructive step. It opens to
 * the output the provider was given.
 */
export function BackgroundTaskEndLine({
  task,
  renderDetails,
  defaultExpanded = false
}: {
  task: BackgroundTaskView
  renderDetails?: () => ReactNode
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const Icon = kindIcon[task.kind]
  const phrase = backgroundTaskEndPhrase(task)
  const icon = <Icon aria-hidden="true" className="size-3.5" />
  const words = (
    <span className="min-w-0 truncate">
      <span className="text-chat-foreground">{task.label}</span> {phrase.before}
      {phrase.code ? (
        <span className={cn(backgroundTaskEndFailed(task.end) && 'text-destructive')}>{phrase.code}</span>
      ) : null}
      {phrase.after}
    </span>
  )
  const hasOutput = Boolean(renderDetails || task.command || task.outputTail)
  return (
    <div data-slot="background-task-end-line" className="flex flex-col">
      {hasOutput ? (
        <DisclosureRow expanded={expanded} onToggle={() => setExpanded(!expanded)} icon={icon}>
          {words}
        </DisclosureRow>
      ) : (
        <div className="flex min-h-control-sm min-w-0 items-center gap-1 px-1 text-sm text-chat-foreground-faint">
          <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>
          {words}
        </div>
      )}
      {expanded && hasOutput ? (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-2">
          {renderDetails ? (
            renderDetails()
          ) : (
            <BackgroundTaskDetails
              command={task.command}
              output={task.outputTail}
              outputDroppedBytes={task.outputDroppedBytes}
              end={task.end}
            />
          )}
        </div>
      ) : null}
    </div>
  )
}

export function BackgroundTaskDetails({
  command,
  output,
  outputDroppedBytes,
  end,
  outputStatus,
  onRetryOutput
}: {
  command?: string
  output?: string
  outputDroppedBytes?: number
  end?: BackgroundTaskEndView
  onRetryOutput?: () => void
  outputStatus?: { message: string } | { error: string }
}) {
  return (
    <ToolDetailContent
      command={command}
      output={output}
      outputDroppedBytes={outputDroppedBytes}
      failed={backgroundTaskEndFailed(end)}
      status={outputStatus}
      onRetryOutput={onRetryOutput}
    />
  )
}
