// Pending GEN-250 design (not approved): a Session's background work while no Turn is active.
// Two honest places are drawn: a strip docked on the composer (recommended) and a line at the
// end of the timeline. Neither is wired into the app.
import { ChevronUp, PanelRight, Square } from 'lucide-react'
import { useState } from 'react'
import { BackgroundWorkMark } from '@/components/session-timeline/background-task-row'
import type { BackgroundTaskView } from '@/components/session-timeline/background-task-view'
import { backgroundTaskCount, backgroundTaskStripLabel } from '@/components/session-timeline/background-task-wording'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'

type BackgroundWorkProps = {
  /** Running and stopping tasks, the most recently started first. */
  tasks: BackgroundTaskView[]
  onOpenTasks: () => void
  onStop: (id: string) => void
}

/** Stop for one task, or its stopping state. A stop the provider did not confirm can be sent again. */
function StopControl({ task, onStop, compact }: { task: BackgroundTaskView; onStop: () => void; compact?: boolean }) {
  if (task.state === 'stopping' && !task.stopUnconfirmed) {
    return (
      <span role="status" className="flex h-control-xs shrink-0 items-center gap-1 px-1.5 text-chat-foreground-faint">
        <Spinner className="size-3.5" />
        Stopping
      </span>
    )
  }
  const label = `Stop ${task.label}`
  return compact ? (
    <IconButton size="xs" side="top" label={label} onClick={onStop}>
      <Square className="size-3 fill-current" />
    </IconButton>
  ) : (
    <Button variant="ghost" size="xs" aria-label={label} onClick={onStop}>
      <Square className="size-3 fill-current" />
      Stop
    </Button>
  )
}

function OpenTasksButton({ onOpen }: { onOpen: () => void }) {
  return (
    <IconButton size="xs" side="top" label="Open Background tasks" onClick={onOpen}>
      <PanelRight />
    </IconButton>
  )
}

function Elapsed({ task }: { task: BackgroundTaskView }) {
  return (
    <span
      className={cn('shrink-0 tabular-nums', task.stopUnconfirmed ? 'text-chat-warning' : 'text-chat-foreground-faint')}
    >
      {task.stopUnconfirmed ? 'stop not confirmed' : task.elapsedLabel}
    </span>
  )
}

/**
 * Background work as a slim strip on the pill composer, in the family of the task and queue trays:
 * the composer's surface, inset by the pill's corner, on the pill with no gap. One task shows its
 * label, elapsed time and Stop; several fold to their count and the latest, and open to a list
 * with Stop on each. The side panel's mark opens the Background tasks tab.
 */
export function BackgroundWorkStrip({
  tasks,
  onOpenTasks,
  onStop,
  defaultExpanded = false
}: BackgroundWorkProps & { defaultExpanded?: boolean }) {
  const [expanded, setExpanded] = useState(defaultExpanded)
  const latest = tasks[0]
  if (!latest) return null
  const several = tasks.length > 1
  const name = several ? `${backgroundTaskCount(tasks.length)} running` : `Background task running: ${latest.label}`
  return (
    <section
      data-slot="background-work"
      aria-label={name}
      className="mx-composer-tray -mb-2 rounded-t-lg rounded-b-none border-b-0 surface-glass text-xs text-chat-foreground"
    >
      <div className="flex h-control-sm min-w-0 items-center gap-1 pr-1">
        {several ? (
          <RowButton
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
            className="h-control-sm min-w-0 flex-1 rounded-t-lg rounded-b-none pl-3"
          >
            <BackgroundWorkMark />
            <span className="shrink-0 text-chat-foreground-faint tabular-nums">
              {backgroundTaskCount(tasks.length)}
            </span>
            {expanded ? (
              <span className="flex-1" />
            ) : (
              <>
                <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">
                  {backgroundTaskStripLabel(latest)}
                </span>
                <Elapsed task={latest} />
              </>
            )}
            <ChevronUp
              aria-hidden="true"
              className={cn(
                'size-3.5 shrink-0 text-chat-foreground-faint transition-transform motion-reduce:transition-none',
                !expanded && 'rotate-180'
              )}
            />
          </RowButton>
        ) : (
          <div className="flex min-w-0 flex-1 items-center gap-2 pl-3">
            <BackgroundWorkMark />
            <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">
              {backgroundTaskStripLabel(latest)}
            </span>
            <Elapsed task={latest} />
            <StopControl task={latest} onStop={() => onStop(latest.id)} />
          </div>
        )}
        <OpenTasksButton onOpen={onOpenTasks} />
      </div>
      {several && expanded ? (
        <ul className="flex max-h-32 flex-col overflow-y-auto pb-1">
          {tasks.map((task) => (
            <li key={task.id} className="flex h-control-sm min-w-0 items-center gap-2 pr-1 pl-8">
              <span className="min-w-0 flex-1 truncate text-chat-foreground-strong">
                {backgroundTaskStripLabel(task)}
              </span>
              <Elapsed task={task} />
              <StopControl task={task} compact onStop={() => onStop(task.id)} />
            </li>
          ))}
        </ul>
      ) : null}
    </section>
  )
}

/**
 * The alternative: one line at the end of the timeline, where a working Turn shows "Working".
 * It names the latest task, or the count, with Stop and the tab beside it, and scrolls with the
 * transcript.
 */
export function BackgroundWorkLine({ tasks, onOpenTasks, onStop }: BackgroundWorkProps) {
  const latest = tasks[0]
  if (!latest) return null
  const several = tasks.length > 1
  return (
    <div
      data-slot="background-work-line"
      role="status"
      className="flex min-h-control-sm min-w-0 items-center gap-1 px-1 text-sm text-chat-foreground-faint"
    >
      <span className="flex size-4 shrink-0 items-center justify-center">
        <BackgroundWorkMark />
      </span>
      <span className="min-w-0 truncate">
        {several ? `${backgroundTaskCount(tasks.length)} running · ` : latest.kind === 'agent' ? '' : 'In background: '}
        <span className="text-chat-foreground">{backgroundTaskStripLabel(latest)}</span>
      </span>
      <span className="shrink-0 text-xs tabular-nums">{latest.elapsedLabel}</span>
      <span className="flex-1" />
      {several ? null : <StopControl task={latest} onStop={() => onStop(latest.id)} />}
      <OpenTasksButton onOpen={onOpenTasks} />
    </div>
  )
}
