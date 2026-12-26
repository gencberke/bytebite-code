import { useRef } from 'react'
import { usesAppFrame } from '@/lib/desktop-platform'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'

type CloseWindowDialogProps = {
  open: boolean
  onCancel: () => void
  onConfirm: () => void
}

/** Closing the last window would quit and stop live work, because work does not continue in the background. */
export function CloseWindowDialog({ open, onCancel, onConfirm }: CloseWindowDialogProps) {
  // The host opens this without a trigger, so the dialog returns focus where it found it.
  const returnFocus = useRef<HTMLElement | null>(null)
  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : onCancel())}>
      <DialogContent
        showCloseButton={false}
        className="sm:max-w-md"
        onOpenAutoFocus={() => {
          returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          returnFocus.current?.focus()
          returnFocus.current = null
        }}
      >
        <DialogHeader>
          <DialogTitle>Stop running work and quit?</DialogTitle>
          <DialogDescription>
            Some sessions are still working or waiting for you. Closing the window quits ByteBite Code and stops them.{' '}
            {usesAppFrame
              ? 'To keep working, cancel and minimize the window.'
              : 'To let work continue when the window closes, turn on Keep sessions running in Settings.'}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={onConfirm}>
            Quit
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
