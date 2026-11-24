// Pending GEN-250 design (not approved): background work in the timeline. A task keeps the row of
// the tool call that started it, and that row stays true after its Turn settles or folds.
import { Bot, Radio, Square, SquareTerminal, Wrench } from 'lucide-react'
import { IconButton } from '@/components/ui/icon-button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import type { BackgroundTaskView } from './background-task-view'
import {
  backgroundTaskEndFailed,
  backgroundTaskEndLabel,
  backgroundTaskEndSentence,
  backgroundTaskVerb
} from './background-task-wording'
import { DisclosureRow } from './disclosure-row'
import { useFold } from './timeline-detail'
import { ToolDetailContent } from './tool-line'

const kindIcon = { command: SquareTerminal, agent: Bot, other: Wrench } satisfies Record<
  BackgroundTaskView['kind'],
  typeof Wrench
>

/**
 * The mark of work that runs in the background, the same in the timeline, on the composer and in
 * the sidebar: a still broadcast mark in the working color. It does not move, because the work it
 * marks may run for hours and is not the agent at work (that is the dashed ring).
 */
export function BackgroundWorkMark({ className }: { className?: string }) {
  return <Radio aria-hidden="true" className={cn('size-3.5 shrink-0 text-agent-working', className)} />
}

function TaskState({ task }: { task: BackgroundTaskView }) {
  if (task.state === 'running') {
    return (
      <span className="flex shrink-0 items-center gap-1 text-xs tabular-nums">
        <BackgroundWorkMark />
        <span>in background · {task.elapsedLabel}</span>
      </span>
    )
  }
  if (task.state === 'stopping') {
    return task.stopUnconfirmed ? (
      <span className="shrink-0 text-xs text-chat-warning">stop not confirmed</span>
    ) : (
      <span className="flex shrink-0 items-center gap-1 text-xs">
        <Spinner className="size-3.5" />
        <span>stopping</span>
      </span>
    )
  }
  return (
    <span className="flex shrink-0 items-center gap-2 text-xs tabular-nums">
      {task.end ? (
        <span className={cn(backgroundTaskEndFailed(task.end) && 'text-destructive')}>
          {backgroundTaskEndLabel(task.end)}
        </span>
      ) : null}
      <span>{task.elapsedLabel}</span>
    </span>
  )
}

/**
 * A background task's row: its kind, verb and label, then how it runs or how it ended. Running,
 * it has Stop beside it; a stop the provider did not confirm can be sent again. It opens to the
 * command and the most recent output, as a tool line does.
 */
export function BackgroundTaskRow({
  task,
  onStop,
  defaultExpanded = false
}: {
  task: BackgroundTaskView
  onStop: () => void
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const Icon = kindIcon[task.kind]
  const canStop = task.state === 'running' || (task.state === 'stopping' && task.stopUnconfirmed)
  return (
    <div data-slot="background-task-row" className="flex flex-col">
      <div className="flex min-w-0 items-center gap-1">
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={<Icon aria-hidden="true" className="size-3.5" />}
          trailing={<TaskState task={task} />}
          className="min-w-0 flex-1"
        >
          <span className="shrink-0">{backgroundTaskVerb(task)}</span>
          <span className="min-w-0 truncate text-chat-foreground">{task.label}</span>
        </DisclosureRow>
        {canStop ? (
          <IconButton size="xs" side="top" label={`Stop ${task.label}`} onClick={onStop}>
            <Square className="size-3 fill-current" />
          </IconButton>
        ) : null}
      </div>
      {expanded ? (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-1">
          {task.droppedLabel ? <span className="text-xs text-chat-foreground-faint">{task.droppedLabel}</span> : null}
          <ToolDetailContent
            command={task.command}
            output={task.outputTail}
            failed={backgroundTaskEndFailed(task.end)}
          />
        </div>
      ) : null}
    </div>
  )
}

/**
 * The first row of a Turn the provider began by itself: no user message, only which task ended
 * and how. It sits where the user's message would, on the reply's left edge, and opens to the
 * output the provider was given.
 */
export function ProviderOriginNotice({
  task,
  defaultExpanded = false
}: {
  task: BackgroundTaskView
  defaultExpanded?: boolean
}) {
  const [expanded, setExpanded] = useFold(defaultExpanded)
  const Icon = kindIcon[task.kind]
  const failed = backgroundTaskEndFailed(task.end)
  return (
    <div data-slot="provider-origin-notice" className="flex flex-col">
      <DisclosureRow
        expanded={expanded}
        onToggle={() => setExpanded(!expanded)}
        icon={<Icon aria-hidden="true" className={cn('size-3.5', failed && 'text-destructive')} />}
        className="text-chat-foreground"
      >
        <span className="min-w-0 truncate">{backgroundTaskEndSentence(task)}</span>
      </DisclosureRow>
      {expanded ? (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-1">
          {task.droppedLabel ? <span className="text-xs text-chat-foreground-faint">{task.droppedLabel}</span> : null}
          <ToolDetailContent command={task.command} output={task.outputTail} failed={failed} />
        </div>
      ) : null}
    </div>
  )
}
