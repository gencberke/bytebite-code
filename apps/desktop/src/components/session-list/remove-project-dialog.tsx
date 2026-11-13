import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'

type RemoveProjectDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  name: string
  onConfirm: () => void
}

/** Removing a Project keeps its Sessions in their folder and changes nothing on disk. */
export function RemoveProjectDialog({ open, onOpenChange, name, onConfirm }: RemoveProjectDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="text-base">Remove “{name}”?</DialogTitle>
          <DialogDescription>
            The project is removed from the sidebar. Its sessions stay, listed under their folder. No workspace files
            are removed.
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
            Remove
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
