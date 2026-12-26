import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { RemoteSettings } from './remote-settings'
import type { RemoteView } from './remote-view'

export function DevicesDialog({ view, onClose }: { view: RemoteView; onClose(): void }) {
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        className="flex max-h-[calc(100dvh-2rem)] flex-col gap-6 overflow-y-auto sm:max-w-xl"
        onEscapeKeyDown={(event) => {
          // Escape in an open row closes that row first.
          if (event.target instanceof Element && event.target.closest('[data-slot="device-panel"]'))
            event.preventDefault()
        }}
        showCloseButton={!view.recovery}
      >
        <DialogHeader>
          <DialogTitle>Devices</DialogTitle>
          <DialogDescription>Open another computer’s sessions, or let your devices open this one.</DialogDescription>
        </DialogHeader>
        <RemoteSettings view={view} />
      </DialogContent>
    </Dialog>
  )
}
