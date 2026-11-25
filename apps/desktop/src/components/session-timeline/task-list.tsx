import { CheckCircleIcon, EmptyCircleIcon, RecordIcon, TasksIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import type { TaskListView, TaskStatus } from './timeline-view'

const statusIcon: Record<TaskStatus, { icon: typeof EmptyCircleIcon; className: string; label: string }> = {
  pending: { icon: EmptyCircleIcon, className: 'text-chat-foreground-faint', label: 'To do' },
  'in-progress': { icon: RecordIcon, className: 'text-agent-working', label: 'In progress' },
  done: { icon: CheckCircleIcon, className: 'text-status-success', label: 'Done' }
}

export function taskProgress(list: TaskListView) {
  const done = list.tasks.filter((task) => task.status === 'done').length
  return { done, total: list.tasks.length, label: `Tasks ${done}/${list.tasks.length}` }
}

/** One task: a status icon and its text. Done tasks fade; the current one reads strongest. */
export function TaskRow({ task }: { task: TaskListView['tasks'][number] }) {
  const status = statusIcon[task.status]
  const Icon = status.icon
  return (
    <li className="flex items-start gap-2">
      <Icon aria-label={status.label} className={cn('mt-0.5 size-4 shrink-0', status.className)} />
      <span
        className={cn(
          'min-w-0 flex-1',
          task.status === 'done' && 'text-chat-foreground-faint',
          task.status === 'in-progress' && 'text-chat-foreground-strong'
        )}
      >
        {task.text}
      </span>
    </li>
  )
}

/**
 * The agent's task list as an Item in the timeline. It stays visible when the turn folds,
 * like the final answer (orca-screens.md, Turn bar).
 */
export function TaskList({ list }: { list: TaskListView }) {
  const progress = taskProgress(list)
  return (
    <section data-slot="task-list" aria-label={progress.label} className="flex flex-col gap-1.5 px-1 text-sm text-chat-foreground">
      <header className="flex items-center gap-2 text-chat-foreground-faint">
        <TasksIcon className="size-4" />
        <span className="tabular-nums">{progress.label}</span>
      </header>
      <ul className="flex flex-col gap-1">
        {list.tasks.map((task) => (
          <TaskRow key={task.id} task={task} />
        ))}
      </ul>
    </section>
  )
}
