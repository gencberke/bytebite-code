import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { ComparisonDigits } from './comparison-digits'
import { PermissionChoice } from './permission-choice'
import type { ConnectionRequest } from './remote-view'
import { countdown, useSecondsLeft } from './use-seconds-left'

/** Opens over any screen: the person who asked is waiting for this computer. */
export function ConnectionRequestDialog({
  request,
  busy,
  onLater
}: {
  request: ConnectionRequest
  busy: boolean
  onLater(): void
}) {
  const [chosen, setChosen] = useState(request.requested)
  const seconds = useSecondsLeft(request.expires)
  return (
    <Dialog open onOpenChange={(open) => !open && onLater()}>
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto text-row"
        // Typing must not land on a permission when this opens by itself.
        tabIndex={-1}
        onOpenAutoFocus={(event) => {
          event.preventDefault()
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus()
        }}
      >
        <DialogHeader>
          <DialogTitle>
            <bdi>{request.name}</bdi> wants to use this computer
          </DialogTitle>
          <DialogDescription>
            Allow it only if you just asked from that device and it shows the same number.
          </DialogDescription>
        </DialogHeader>
        <ComparisonDigits digits={request.digits} className="surface-inset" />
        <PermissionChoice offered={request.requested} chosen={chosen} disabled={busy} onChange={setChosen} />
        <p className="text-xs text-muted-foreground">
          It sees your messages and changes, and agents it starts run commands here.
        </p>
        <div className="flex flex-wrap items-center gap-2">
          <span className="mr-auto text-xs text-muted-foreground">
            {seconds ? `Expires in ${countdown(seconds)}` : <span role="alert">This request expired.</span>}
          </span>
          <Button variant="outline" disabled={busy || !seconds} onClick={() => request.decide(false, [])}>
            Deny
          </Button>
          <Button disabled={busy || !seconds} onClick={() => request.decide(true, chosen)}>
            Numbers match, allow
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}

/** Shows one request at a time. A request set aside stays in the device list. */
export function ConnectionRequests({
  requests,
  busy,
  unapproved,
  onAcknowledge
}: {
  requests: ConnectionRequest[]
  busy: boolean
  /** Why the last approval failed. A closed dialog alone would look like success. */
  unapproved?: string
  onAcknowledge(): void
}) {
  if (unapproved)
    return (
      <Dialog open onOpenChange={(open) => !open && onAcknowledge()}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Access was not allowed</DialogTitle>
            <DialogDescription>{unapproved}</DialogDescription>
          </DialogHeader>
          <Button className="justify-self-end" onClick={onAcknowledge}>
            OK
          </Button>
        </DialogContent>
      </Dialog>
    )
  const request = requests.find((item) => !item.postponed)
  if (!request) return null
  return <ConnectionRequestDialog key={request.id} request={request} busy={busy} onLater={request.postpone} />
}
