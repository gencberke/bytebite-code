import { NativeSelect } from '@/components/ui/native-select'
import { RowButton } from '@/components/ui/row-button'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { useFormViewport } from './account/form-viewport'
import { Button } from '@/components/ui/button'
import { CheckLgIcon, ExclamationMarkCircleIcon, PlusIcon, WarningIcon, XIcon } from '@/components/ui/icons'
import { Laptop, LogOut, Monitor, Smartphone } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { useSubmission } from './account/forms'
import { GoogleAccount } from './account/google'
import type { Directory, DirectoryRequest } from './connection/directory'
import type { RemoteDirectorySnapshot as Snapshot, RemoteDirectoryDevice as Device, RemoteScope } from './contracts'
import { Notifications } from './notifications'

export function Modal({ name, close, children }: { name: string; close: () => void; children: ReactNode }) {
  const viewport = useFormViewport()
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent
        showCloseButton={false}
        aria-describedby={undefined}
        className="bb-dialog flex flex-col gap-3 overflow-y-auto overscroll-contain p-4 text-row sm:max-w-md sm:p-6"
        style={viewport}
        onInteractOutside={(event) => event.preventDefault()}
      >
        <DialogTitle className="sr-only">{name}</DialogTitle>
        {children}
      </DialogContent>
    </Dialog>
  )
}
function PanelTitle({ children, close }: { children: ReactNode; close: () => void }) {
  return (
    <header className="bb-panel-title">
      <h2>{children}</h2>
      <Button variant="ghost" size="icon" onClick={close} aria-label="Close">
        <XIcon size={18} />
      </Button>
    </header>
  )
}
const scopeNames: Record<RemoteScope, string> = {
  read: 'Sessions',
  operate: 'Agent control',
  respond: 'Requests',
  fileRead: 'Read files',
  fileWrite: 'Write files',
  terminal: 'Terminal',
  import: 'Import sessions'
}

export function Environments({
  snapshot,
  deviceId,
  selected,
  select,
  pair,
  close
}: {
  snapshot: Snapshot
  deviceId: string
  selected?: string
  select: (id: string) => void
  pair: () => void
  close: () => void
}) {
  const hosts = snapshot.devices.filter((d) => d.role === 'host' && !d.suspended)
  return (
    <>
      <PanelTitle close={close}>Computers</PanelTitle>
      <p className="bb-muted">Your sessions and files stay on the computer you choose.</p>
      <div className="bb-list">
        {hosts.map((host) => {
          const grant = snapshot.bindings.find((b) => b.hostId === host.endpointId && b.clientId === deviceId)
          return (
            <RowButton
              key={host.endpointId}
              current={selected === host.endpointId}
              type="button"
              className="bb-item bb-computer"
              disabled={!grant}
              aria-current={selected === host.endpointId}
              onClick={() => select(host.endpointId)}
            >
              <Monitor size={18} />
              <span className="bb-grow">
                <strong>
                  <bdi>{host.label}</bdi>
                </strong>
                <span className="bb-muted">
                  {grant ? grant.scopes.map((s) => scopeNames[s]).join(' · ') : 'Pair this computer to connect'}
                </span>
              </span>
              <span className="bb-presence" data-online={host.online}>
                {host.online ? 'Online' : 'Offline'}
              </span>
              {selected === host.endpointId && <CheckLgIcon size={15} />}
            </RowButton>
          )
        })}
      </div>
      <Button variant="outline" className="w-full" onClick={pair}>
        <PlusIcon size={16} /> Pair a computer
      </Button>
    </>
  )
}

function Devices({ snapshot, deviceId, request }: { snapshot: Snapshot; deviceId: string; request: DirectoryRequest }) {
  const [choice, choose] = useState<{ target: Device; action: 'suspend' | 'forget' }>()
  const submit = useSubmission()
  const current = snapshot.devices.find((d) => d.endpointId === deviceId)
  async function confirm() {
    if (!choice) return
    const result = await request({ kind: choice.action, endpointId: choice.target.endpointId })
    if (result.kind !== 'ok') throw new Error('This device could not be updated.')
    choose(undefined)
  }
  return (
    <section className="bb-section">
      <h3>Devices</h3>
      <p className="bb-muted">
        This browser is signed in as <bdi>{current?.label}</bdi>. Suspending a device removes its pairings. An offline
        computer may take up to 45 seconds to disconnect.
      </p>
      <div className="bb-list">
        {snapshot.devices.map((d) => (
          <div className="bb-item" key={d.endpointId}>
            {d.role === 'host' ? <Laptop size={18} /> : <Smartphone size={18} />}
            <div className="bb-grow">
              <strong>
                <bdi>{d.label}</bdi>
                {d.endpointId === deviceId && ' (this device)'}
              </strong>
              <span className="bb-muted">
                {d.suspended
                  ? 'Suspended'
                  : d.online
                    ? 'Online'
                    : 'Last seen ' + new Date(d.lastSeenMs).toLocaleString()}{' '}
                · {d.endpointId.slice(0, 8)}
              </span>
            </div>
            {d.endpointId !== deviceId && (
              <Button
                variant="link"
                size="sm"
                className="px-0"
                disabled={submit.busy}
                onClick={() => {
                  submit.clear()
                  choose({ target: d, action: d.suspended ? 'forget' : 'suspend' })
                }}
              >
                {d.suspended ? 'Forget' : 'Suspend'}
              </Button>
            )}
          </div>
        ))}
      </div>
      {choice && (
        <div className="bb-confirm" role="group" aria-label="Confirm device action">
          <strong>
            <WarningIcon size={16} /> {choice.action === 'suspend' ? 'Suspend' : 'Forget'}{' '}
            <bdi>{choice.target.label}</bdi>?
          </strong>
          <p>
            {choice.action === 'suspend'
              ? 'Active shells and file transfers on this device will end. Sign in and pair again to restore access.'
              : 'Remove this device from the list. Its old key will remain blocked.'}
          </p>
          <div className="bb-row">
            <Button variant="outline" disabled={submit.busy} onClick={() => choose(undefined)}>
              Cancel
            </Button>
            <Button variant="destructive" disabled={submit.busy} onClick={() => void submit.run(confirm)}>
              {choice.action === 'suspend' ? 'Suspend device' : 'Forget device'}
            </Button>
          </div>
        </div>
      )}
      {submit.error && (
        <p className="bb-error" role="alert">
          {submit.error}
        </p>
      )}
    </section>
  )
}

export function Account({
  directory,
  snapshot,
  close,
  signOut
}: {
  directory: Directory
  snapshot: Snapshot
  close: () => void
  signOut: () => Promise<void>
}) {
  const submit = useSubmission()
  const [confirm, setConfirm] = useState(false)
  const { request } = directory
  async function theme(value: string) {
    const reply = await request({
      kind: 'preferences',
      version: snapshot.version,
      language: snapshot.language,
      theme: value
    })
    if (reply.kind !== 'ok') throw new Error('Unable to update your theme.')
    await request({ kind: 'sync' })
  }
  return (
    <>
      <PanelTitle close={close}>Account and devices</PanelTitle>
      <div className="bb-section">
        <strong>@{snapshot.username}</strong>
        <span className="bb-muted">{location.origin}</span>
        <label className="bb-row bb-theme">
          Account theme
          <NativeSelect
            className="w-auto"
            disabled={submit.busy}
            value={snapshot.theme}
            onChange={(e) => void submit.run(() => theme(e.target.value))}
          >
            <option value="system">System</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </NativeSelect>
        </label>
        {submit.error && (
          <p className="bb-error" role="alert">
            {submit.error}
          </p>
        )}
      </div>
      <Devices snapshot={snapshot} request={request} deviceId={directory.device.id} />
      <Notifications request={request} />
      <GoogleAccount request={request} />
      <section className="bb-section">
        {confirm ? (
          <div className="bb-confirm">
            <strong>
              <ExclamationMarkCircleIcon size={16} /> Sign out of this browser?
            </strong>
            <p>
              This removes its pairings, notifications and local drafts. Work already sent to a computer continues
              there.
            </p>
            <div className="bb-row">
              <Button variant="outline" disabled={submit.busy} onClick={() => setConfirm(false)}>
                Cancel
              </Button>
              <Button variant="destructive" disabled={submit.busy} onClick={() => void submit.run(signOut)}>
                Sign out and remove
              </Button>
            </div>
          </div>
        ) : (
          <Button variant="outline" className="w-full" onClick={() => setConfirm(true)}>
            <LogOut size={16} />
            Sign out
          </Button>
        )}
      </section>
    </>
  )
}
