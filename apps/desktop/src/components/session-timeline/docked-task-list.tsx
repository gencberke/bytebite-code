import { ChevronUp, ListChecks } from 'lucide-react'
import { useState } from 'react'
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
  const current = list.tasks.find((task) => task.status === 'in-progress') ?? list.tasks.find((task) => task.status === 'pending')

  return (
    <section data-slot="docked-task-list" aria-label={progress.label} className="rounded-md border bg-muted/30 text-xs text-foreground">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
        className="flex h-8 w-full items-center gap-2 rounded-md px-3 text-left outline-none hover:bg-accent/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      >
        <ListChecks className="size-3.5 shrink-0 text-muted-foreground" />
        <span className="shrink-0 text-muted-foreground tabular-nums">{progress.label}</span>
        {!expanded && current ? <span className="min-w-0 flex-1 truncate">{current.text}</span> : <span className="flex-1" />}
        <ChevronUp className={cn('size-3.5 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none', !expanded && 'rotate-180')} />
      </button>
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
