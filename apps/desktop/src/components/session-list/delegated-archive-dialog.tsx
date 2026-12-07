import { useRef } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { ProviderMark } from './provider-mark'
import type { DelegatedArchiveTaskView, DelegatedArchiveView } from './delegated-archive-view'
import {
  archiveAlreadyWaits,
  archiveWhenTheyEnd,
  delegatedArchiveTitle,
  delegatedResultsNotSent,
  delegatedTasksRunning,
  stopAndArchive
} from './delegated-archive-wording'

/** Rows the task well shows before it scrolls; the next row shows in part, so the scroll is seen. */
const visibleTasks = 4

type DelegatedArchiveDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  view: DelegatedArchiveView
  onArchiveWhenTheyEnd: () => void
  onStopAndArchive: () => void
  /** Gives focus back when the dialog has gone, since the menu that opened it is gone too. */
  returnFocus?: () => void
}

/**
 * Pending (GEN-69, variant A, the owner's choice of 2026-12-07): Archive met running delegated
 * tasks, so the dialog names them and offers the owner's three choices (D-77). Cancel holds focus,
 * Escape is Cancel, and Stop and archive carries the destructive fill. A refusal from another
 * blocker stays in the dialog. While an archive already waits, Archive offers the same choice and
 * says it waits: Archive when they end keeps that request, Stop and archive replaces it.
 */
export function DelegatedArchiveDialog({
  open,
  onOpenChange,
  view,
  onArchiveWhenTheyEnd,
  onStopAndArchive,
  returnFocus
}: DelegatedArchiveDialogProps) {
  const cancel = useRef<HTMLButtonElement>(null)
  const count = view.tasks.length
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        showCloseButton={false}
        className="sm:max-w-md"
        onOpenAutoFocus={(event) => {
          // The safe choice takes focus, so Return dismisses rather than archives.
          event.preventDefault()
          cancel.current?.focus()
        }}
        onCloseAutoFocus={
          returnFocus &&
          ((event) => {
            event.preventDefault()
            returnFocus()
          })
        }
      >
        <DialogHeader>
          <DialogTitle>{delegatedArchiveTitle(view.sessionTitle)}</DialogTitle>
          <DialogDescription>
            {delegatedTasksRunning(count)} {view.waiting ? `${archiveAlreadyWaits(count)} ` : null}
            {delegatedResultsNotSent(count)}
          </DialogDescription>
        </DialogHeader>
        <TaskList tasks={view.tasks} />
        {view.refusal ? (
          <p role="alert" className="flex items-start gap-1.5 text-row text-destructive">
            <ExclamationMarkCircleIcon aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
            {view.refusal}
          </p>
        ) : null}
        <DialogFooter>
          <Button ref={cancel} variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={onStopAndArchive}>
            {stopAndArchive}
          </Button>
          <Button onClick={onArchiveWhenTheyEnd}>{archiveWhenTheyEnd(count)}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** The running tasks in a well: provider mark, title fading at its end, time running. */
function TaskList({ tasks }: { tasks: readonly DelegatedArchiveTaskView[] }) {
  const scrolls = tasks.length > visibleTasks
  return (
    <ul
      aria-label="Running delegated tasks"
      // A list taller than the well scrolls, so it takes keyboard focus as a named region.
      tabIndex={scrolls ? 0 : undefined}
      className={scrolls ? 'surface-inset max-h-32 overflow-y-auto p-1 focus-ring' : 'surface-inset p-1'}
    >
      {tasks.map((task) => (
        <li key={task.id} className="flex h-control-sm min-w-0 items-center gap-2 px-2 text-row">
          <ProviderMark provider={task.provider} className="text-muted-foreground" />
          <span className="min-w-0 flex-1 text-fade">{task.title}</span>
          {task.elapsedLabel ? (
            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{task.elapsedLabel}</span>
          ) : null}
        </li>
      ))}
    </ul>
  )
}
