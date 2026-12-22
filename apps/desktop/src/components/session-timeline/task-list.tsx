import { ActivityMark, type ActivityState } from '@/components/ui/activity-mark'
import { RowButton } from '@/components/ui/row-button'
import { ChevronDownMdIcon, TasksIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { useRememberedFold } from './fold-memory'
import type { TaskListView, TaskStatus } from './timeline-view'

const statusIcon: Record<TaskStatus, { state: ActivityState; label: string }> = {
  pending: { state: 'pending', label: 'To do' },
  'in-progress': { state: 'working', label: 'In progress' },
  done: { state: 'done', label: 'Done' }
}

/** Whether every step is reported done. */
export const tasksComplete = (list: TaskListView) => list.tasks.every((task) => task.status === 'done')

export function taskProgress(list: TaskListView) {
  const done = list.tasks.filter((task) => task.status === 'done').length
  return {
    done,
    total: list.tasks.length,
    label: `Tasks ${done}/${list.tasks.length}`
  }
}

/** One task: a status icon and its text. Done tasks fade; the current one reads strongest. */
export function TaskRow({ task, settled }: { task: TaskListView['tasks'][number]; settled?: boolean }) {
  const status =
    settled && task.status === 'in-progress'
      ? { state: 'paused' as const, label: 'Completion not reported' }
      : statusIcon[task.status]
  return (
    <li className="flex items-start gap-2">
      <ActivityMark state={status.state} label={status.label} className="mt-0.5" />
      <span
        className={cn(
          'min-w-0 flex-1',
          task.status === 'done' && 'text-chat-foreground-faint',
          !settled && task.status === 'in-progress' && 'text-chat-foreground-strong'
        )}
      >
        {task.text}
      </span>
    </li>
  )
}

function FoldingTaskList({
  slot,
  list,
  foldId,
  settled = false,
  defaultExpanded = true
}: {
  slot: string
  list: TaskListView
  foldId?: string
  settled?: boolean
  defaultExpanded?: boolean
}) {
  const [open, setOpen] = useRememberedFold(foldId ? [`tasks:${foldId}`] : [], defaultExpanded)
  const current =
    list.tasks.find((task) => task.status === 'in-progress') ?? list.tasks.find((task) => task.status === 'pending')
  const { label } = taskProgress(list)
  return (
    <section data-slot={slot} aria-label={label} className="flex flex-col gap-1 text-sm text-chat-foreground">
      <RowButton
        variant="quiet"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="h-control-sm px-1 text-chat-foreground-faint hover:text-chat-foreground-strong"
      >
        <TasksIcon className="size-4 shrink-0" />
        <span className="shrink-0 tabular-nums" aria-live={settled ? undefined : 'polite'}>
          {label}
        </span>
        <ChevronDownMdIcon className={cn('size-3.5 shrink-0', !open && '-rotate-90')} />
        {!open && current ? <span className="truncate">{current.text}</span> : null}
      </RowButton>
      {open && (
        <ul className="flex flex-col gap-1.5 px-1 pb-1">
          {list.tasks.map((task) => (
            <TaskRow key={task.id} task={task} settled={settled} />
          ))}
        </ul>
      )}
    </section>
  )
}

/** The live list follows the last message even while the agent waits for an answer. */
export function LiveTaskList({ list, foldId }: { list: TaskListView; foldId?: string }) {
  return <FoldingTaskList slot="live-task-list" list={list} foldId={foldId} />
}

/**
 * A settled Turn's committed snapshot. While subagents it launched still run (`working`), its
 * current step reads as in progress; otherwise the step's completion was not reported.
 */
export function TaskList({
  working = false,
  ...props
}: {
  list: TaskListView
  foldId?: string
  working?: boolean
  defaultExpanded?: boolean
}) {
  return <FoldingTaskList slot="task-list" {...props} settled={!working} />
}
