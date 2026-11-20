import { ChevronUp, ListChecks } from 'lucide-react'
import { useState } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { TaskRow, taskProgress } from './task-list'
import type { TaskListView } from './timeline-view'

/**
 * The running turn's task list, docked above the composer so progress stays in view while
 * the timeline scrolls. Folded, it names the current task; open, it lists them all.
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
      className="rounded-lg surface-glass text-xs text-foreground"
    >
      <RowButton
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
        className="h-control-md rounded-lg px-3"
      >
        <ListChecks className="size-3.5 shrink-0 text-muted-foreground" />
        <span className="shrink-0 text-muted-foreground tabular-nums">{progress.label}</span>
        {!expanded && current ? (
          <span className="min-w-0 flex-1 truncate">{current.text}</span>
        ) : (
          <span className="flex-1" />
        )}
        <ChevronUp
          className={cn(
            'size-3.5 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none',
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
