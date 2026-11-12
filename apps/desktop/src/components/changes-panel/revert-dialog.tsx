import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'

type RevertDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** "Turn 3". */
  turnLabel: string
  onConfirm: () => void
}

/**
 * Revert is a destructive trust decision, so it asks in a blocking dialog (STYLEGUIDE,
 * Components). The wording follows C3; the exact effects wait on its spec.
 */
export function RevertDialog({ open, onOpenChange, turnLabel, onConfirm }: RevertDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="text-base">Revert to before {turnLabel.toLowerCase()}?</DialogTitle>
          <DialogDescription>
            The workspace files and the conversation go back to the checkpoint taken before {turnLabel.toLowerCase()}. Changes made since then are discarded.
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            variant="destructive"
            onClick={() => {
              onConfirm()
              onOpenChange(false)
            }}
          >
            Revert
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
