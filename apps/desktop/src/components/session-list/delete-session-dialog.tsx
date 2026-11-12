import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'

type DeleteSessionDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  /** The session's worktree, if it has one: deleting offers to remove it too (G2). */
  worktreeName?: string
  onConfirm: (removeWorktree: boolean) => void
}

/** Deleting is irreversible, so it asks first; Archive is the quiet alternative in the menu. */
export function DeleteSessionDialog({ open, onOpenChange, title, worktreeName, onConfirm }: DeleteSessionDialogProps) {
  const [removeWorktree, setRemoveWorktree] = useState(false)

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="text-base">Delete “{title}”?</DialogTitle>
          <DialogDescription>The session and its history are removed from Sphyrna. Archive keeps them instead.</DialogDescription>
        </DialogHeader>
        {worktreeName ? (
          <label className="flex items-start gap-2 text-sm">
            <Checkbox checked={removeWorktree} onCheckedChange={(checked) => setRemoveWorktree(checked === true)} className="mt-0.5" />
            <span className="flex flex-col gap-0.5">
              <span>Also remove its worktree</span>
              <span className="font-mono text-xs text-muted-foreground">{worktreeName}</span>
            </span>
          </label>
        ) : null}
        <DialogFooter>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            variant="destructive"
            onClick={() => {
              onConfirm(removeWorktree)
              onOpenChange(false)
            }}
          >
            Delete
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
