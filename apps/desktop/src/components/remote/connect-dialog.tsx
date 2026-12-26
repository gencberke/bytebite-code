import { useState, type ComponentProps } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Enroll } from './enroll'
import { permissions, type Permission } from './remote-view'

type PairOffer = {
  name: string
  digits: string
  approved: boolean
  online: boolean
  rights: Permission[]
  open(): void
}
export type ConnectView = {
  origin: string
  label?: string
  username?: string
  account?: string
  recovery?: string
  message?: string
  busy: boolean
  available: boolean
  offer?: PairOffer
  enrollment: ComponentProps<typeof Enroll>['view']
  dismiss(): void
  saved(): void
  redeem(code: string, scopes: Permission[]): void
  signOut(): void
}

function CodeEntry({ view }: { view: ConnectView }) {
  const [rights, setRights] = useState<Permission[]>(['read', 'operate', 'respond'])
  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(event) => {
        event.preventDefault()
        const data = new FormData(event.currentTarget)
        if (!view.busy) view.redeem(String(data.get('code') ?? ''), rights)
      }}
    >
      <label className="flex flex-col gap-1">
        One-time pairing code
        <Input
          name="code"
          autoComplete="off"
          required
          placeholder="XXXX-XXXX-XXXX"
          maxLength={32}
          spellCheck={false}
          className="font-mono uppercase"
        />
      </label>
      <fieldset className="grid gap-2 text-row" disabled={view.busy}>
        <legend className="mb-2 font-medium">Requested access</legend>
        {(Object.keys(permissions) as Permission[]).map((right) => (
          <label key={right} className="flex items-start gap-2">
            <Checkbox
              className="mt-0.5"
              checked={rights.includes(right)}
              disabled={right === 'read' || view.busy || (right === 'import' && !rights.includes('operate'))}
              onCheckedChange={(checked) =>
                setRights((current) =>
                  checked
                    ? [...current, right]
                    : current.filter((s) => s !== right && !(right === 'operate' && s === 'import'))
                )
              }
            />
            {permissions[right]}
          </label>
        ))}
      </fieldset>
      {rights.some((r) => r === 'fileWrite' || r === 'terminal') && (
        <p className="text-xs text-status-warning-text">
          A shell can run commands as the signed-in user. Uploads can change files on that computer.
        </p>
      )}
      <Button type="submit" disabled={!view.available || view.busy}>
        Request pairing
      </Button>
    </form>
  )
}
export function ConnectDialog({ view }: { view: ConnectView }) {
  const [confirm, setConfirm] = useState(false)
  const offer = view.offer
  const enrolled = !!view.account
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) view.dismiss()
      }}
    >
      <DialogContent
        style={{ maxHeight: 'calc(100dvh - 2rem)' }}
        className="overflow-y-auto text-row"
        showCloseButton={!view.recovery}
      >
        <DialogHeader>
          <DialogTitle>
            {view.recovery
              ? 'Save your recovery code'
              : offer?.approved
                ? 'Computer paired'
                : offer
                  ? 'Compare the numbers'
                  : 'Pair a computer'}
          </DialogTitle>
          <DialogDescription>
            {view.recovery
              ? 'Keep this code in a password manager. It is shown only once.'
              : offer
                ? offer.approved
                  ? 'Review the access granted by the other computer.'
                  : 'Approve the request on the other computer only if both numbers match.'
                : enrolled
                  ? 'On the other computer, open Settings → Remote access and create a code.'
                  : 'Use the same account on both computers. Incoming access on this device stays unchanged.'}
          </DialogDescription>
        </DialogHeader>
        {view.message && (
          <p role="alert" className="text-destructive wrap-anywhere">
            {view.message}
          </p>
        )}
        {view.recovery ? (
          <>
            <code className="select-text rounded-md bg-muted p-3 text-center wrap-anywhere">{view.recovery}</code>
            <Button onClick={view.saved}>I saved it</Button>
          </>
        ) : enrolled ? (
          <>
            <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
              <span className="min-w-0 flex-1 wrap-anywhere">
                <bdi>{view.username}</bdi> · <bdi>{view.label}</bdi>
                <br />
                {view.origin}
              </span>
              {!confirm ? (
                <Button size="xs" variant="ghost" disabled={view.busy} onClick={() => setConfirm(true)}>
                  Sign out
                </Button>
              ) : (
                <>
                  <Button size="xs" variant="ghost" onClick={() => setConfirm(false)}>
                    Cancel
                  </Button>
                  <Button size="xs" variant="destructive" disabled={view.busy} onClick={view.signOut}>
                    Confirm sign out
                  </Button>
                </>
              )}
            </div>
            {offer ? (
              <div className="grid gap-3">
                <bdi className="font-medium">{offer.name}</bdi>
                {offer.approved ? (
                  <>
                    <ul className="list-disc space-y-1 pl-4">
                      {offer.rights.map((right) => (
                        <li key={right}>{permissions[right]}</li>
                      ))}
                    </ul>
                    <Button onClick={offer.open} disabled={view.busy || !offer.online}>
                      {offer.online ? 'Open computer' : 'Waiting for the computer…'}
                    </Button>
                  </>
                ) : (
                  <>
                    <code
                      aria-label="Comparison digits"
                      className="select-text rounded-md bg-muted px-3 py-4 text-center text-title tabular-nums"
                    >
                      {offer.digits.slice(0, 4)} {offer.digits.slice(4)}
                    </code>
                    <p role="status" className="text-center text-muted-foreground">
                      Waiting for approval…
                    </p>
                  </>
                )}
              </div>
            ) : (
              <CodeEntry view={view} />
            )}
          </>
        ) : (
          <Enroll view={view.enrollment} origin={view.origin} outgoing />
        )}
      </DialogContent>
    </Dialog>
  )
}
