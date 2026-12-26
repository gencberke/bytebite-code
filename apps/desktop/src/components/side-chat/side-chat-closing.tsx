import { useEffect, useRef } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'

const undoMs = 10_000

/**
 * Pending (GEN-374): the one way back to a closed Side chat. It floats near the tab that
 * closed, clear of both composers, and outlives hiding the panel.
 */
export function SideChatClosedToast({
  expires = true,
  onUndo,
  onExpire
}: {
  /** A fixture can hold it open for review. */
  expires?: boolean
  onUndo: () => void
  onExpire: () => void
}) {
  const expire = useRef(onExpire)
  expire.current = onExpire
  useEffect(() => {
    if (!expires) return
    const timer = setTimeout(() => expire.current(), undoMs)
    return () => clearTimeout(timer)
  }, [expires])
  return (
    <div
      role="status"
      className="surface-floating absolute top-24 right-4 z-50 flex items-center gap-2 py-1 pr-1 pl-3 text-row"
    >
      Side chat discarded
      <Button variant="ghost" size="sm" onClick={onUndo}>
        Undo (10s)
      </Button>
    </div>
  )
}

/** Pending (GEN-374): closing the tab discards the chat, so work in progress is never dropped silently. */
export function StopAndCloseDialog({
  open,
  onCancel,
  onConfirm
}: {
  open: boolean
  onCancel: () => void
  onConfirm: () => void
}) {
  // The tab's close button opens this without a trigger, so the dialog returns focus itself.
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
          const target = returnFocus.current?.isConnected
            ? returnFocus.current
            : document.querySelector<HTMLElement>('[data-panel-tab][aria-current]')
          target?.focus({ preventScroll: true })
          returnFocus.current = null
        }}
      >
        <DialogHeader>
          <DialogTitle>Stop and close Side chat?</DialogTitle>
          <DialogDescription>
            This stops the side task and discards its messages and draft. File changes stay. The main conversation keeps
            going.
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="destructive" onClick={onConfirm}>
            Stop and close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
