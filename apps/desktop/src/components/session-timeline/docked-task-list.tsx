import { ChevronUpMdIcon, TasksIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { TaskRow, taskProgress } from './task-list'
import type { TaskListView } from './timeline-view'

/**
 * The running Turn's task list as a tray on top of the card composer, so the model's own
 * roadmap (Claude's TodoWrite, Codex's plan updates) stays in view while the timeline scrolls.
 * It shares the composer's surface, is inset by the card's corner so its sides meet the card's
 * straight edge, and sits on the card with no gap: it takes back the dock's gap, and the queue
 * tray, when one shows, continues it. Folded, it shows progress and the current step; open, it
 * lists every step.
 */
export function DockedTaskList({ list, defaultExpanded = false }: { list: TaskListView; defaultExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const progress = taskProgress(list)
  const current =
    list.tasks.find((task) => task.status === 'in-progress') ?? list.tasks.find((task) => task.status === 'pending')

  return (
    <section
      data-slot="docked-task-list"
      aria-label={progress.label}
      className="mx-composer-tray -mb-2 rounded-t-lg rounded-b-none border-b-0 surface-glass text-xs text-chat-foreground"
    >
      <RowButton
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
        className="h-control-sm rounded-t-lg rounded-b-none px-3"
      >
        <TasksIcon className="size-3.5 shrink-0 text-chat-foreground-faint" />
        <span className="shrink-0 text-chat-foreground-faint tabular-nums">
          {progress.done} of {progress.total}
        </span>
        {!expanded && current ? (
          <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">{current.text}</span>
        ) : (
          <span className="flex-1" />
        )}
        <ChevronUpMdIcon
          className={cn(
            'size-3.5 shrink-0 text-chat-foreground-faint transition-transform motion-reduce:transition-none',
            !expanded && 'rotate-180'
          )}
        />
      </RowButton>
      {expanded ? (
        <ul className="flex max-h-40 flex-col gap-1 overflow-y-auto px-3 pb-2 text-sm">
          {list.tasks.map((task) => (
            <TaskRow key={task.id} task={task} />
          ))}
        </ul>
      ) : null}
    </section>
  )
}
