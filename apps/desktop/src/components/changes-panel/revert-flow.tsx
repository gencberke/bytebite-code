import { ArrowRotateCcwIcon, CheckLgIcon, ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import type { RevertFlowView } from './revert-flow-view'

/** Pending breadth design. Its source states whether the operation is simulated. */
export function RevertFlow({
  view,
  onCancel,
  onConfirm,
  onClose
}: {
  view: RevertFlowView
  onCancel(): void
  onConfirm(): void
  onClose(): void
}) {
  const busy = view.phase === 'backing-up' || view.phase === 'restoring'
  const inspect = view.phase === 'inspect'
  const title = inspect
    ? `Revert to before ${view.turnLabel.toLowerCase()}?`
    : view.phase === 'backing-up'
      ? 'Backing up current files…'
      : view.phase === 'restoring'
        ? 'Restoring files and conversation…'
        : view.phase === 'success'
          ? `Returned to before ${view.turnLabel.toLowerCase()}`
          : 'Revert unavailable'
  const close = () => {
    if (!busy) {
      if (inspect) onCancel()
      else onClose()
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto"
        data-revert-phase={view.phase}
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            {busy ? (
              <Spinner />
            ) : view.phase === 'success' ? (
              <CheckLgIcon className="size-4 text-status-success" />
            ) : view.phase === 'unavailable' ? (
              <ExclamationMarkCircleIcon className="size-4 text-status-warning" />
            ) : (
              <ArrowRotateCcwIcon className="size-4" />
            )}
            {title}
          </DialogTitle>
          <DialogDescription>
            {view.phase === 'unavailable'
              ? view.reason
              : view.phase === 'success'
                ? 'The selected turn and later work have been removed. You can continue from the retained conversation.'
                : `Workspace files return to their state before ${view.turnLabel.toLowerCase()}. The selected turn and later conversation are removed.`}
          </DialogDescription>
        </DialogHeader>
        {view.phase !== 'unavailable' ? (
          <>
            <div className="space-y-2 text-row">
              <p>
                {view.removedTurns} {view.removedTurns === 1 ? 'turn' : 'turns'} · {view.queuedWork} queued{' '}
                {view.queuedWork === 1 ? 'message' : 'messages'}
              </p>
              {view.affectedPaths.length ? (
                <ul
                  aria-label="Affected files"
                  className="surface-inset max-h-40 overflow-y-auto px-3 py-2 font-mono text-xs"
                >
                  {view.affectedPaths.map((path) => (
                    <li key={path} className="break-all py-1">
                      {path}
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="text-muted-foreground">No workspace file changes.</p>
              )}
            </div>
            <div className="surface-inset space-y-1 px-3 py-2 text-xs">
              <p className="font-medium">Mock backup destination</p>
              <p className="break-all font-mono text-muted-foreground">{view.backupDestination}</p>
              <p className="text-muted-foreground">Preview only. No backup is written; retention is not defined.</p>
            </div>
          </>
        ) : null}
        <p className="text-xs text-muted-foreground">{view.notice}</p>
        <DialogFooter>
          {inspect ? (
            <>
              <Button variant="ghost" onClick={onCancel} autoFocus>
                Cancel
              </Button>
              <Button variant="destructive" onClick={onConfirm}>
                Revert
              </Button>
            </>
          ) : busy ? (
            <Button variant="ghost" disabled>
              Revert in progress
            </Button>
          ) : (
            <Button variant="ghost" onClick={onClose}>
              Close
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
