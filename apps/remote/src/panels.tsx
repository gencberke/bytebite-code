import { NativeSelect } from '@/components/ui/native-select'
import { RowButton } from '@/components/ui/row-button'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { useFormViewport } from './account/form-viewport'
import { Button } from '@/components/ui/button'
import { CheckLgIcon, ExclamationMarkCircleIcon, WarningIcon, XIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { deviceIcon } from '@/components/remote/remote-view'
import { LogOut } from 'lucide-react'
import { useState, type ReactNode } from 'react'
import { field, useSubmission } from './account/forms'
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
  connect,
  close
}: {
  snapshot: Snapshot
  deviceId: string
  selected?: string
  select: (id: string) => void
  connect: (id: string) => void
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
          const Icon = deviceIcon(host.kind)
          return (
            <div key={host.endpointId} className="flex items-center gap-1">
              <RowButton
                current={selected === host.endpointId}
                type="button"
                className="bb-item bb-computer"
                disabled={!grant && !host.online}
                aria-current={selected === host.endpointId}
                onClick={() => (grant ? select : connect)(host.endpointId)}
              >
                <Icon size={18} />
                <span className="bb-grow">
                  <strong>
                    <bdi>{host.label}</bdi>
                  </strong>
                  <span className="bb-muted">
                    {grant
                      ? grant.scopes.map((s) => scopeNames[s]).join(' · ')
                      : host.online
                        ? 'Connect…'
                        : 'Open ByteBite Code there to connect'}
                  </span>
                </span>
                <span className="bb-presence" data-online={host.online}>
                  {host.online ? 'Online' : 'Offline'}
                </span>
                {selected === host.endpointId && <CheckLgIcon size={15} />}
              </RowButton>
              {grant && host.online && (
                <Button variant="ghost" size="sm" onClick={() => connect(host.endpointId)}>
                  Change access
                </Button>
              )}
            </div>
          )
        })}
      </div>
    </>
  )
}

type Listed = { id: string; keys: Device[]; name: Device; mine: boolean }
function listed(devices: Device[], deviceId: string): Listed[] {
  const groups = new Map<string, Device[]>()
  for (const device of devices) {
    const id = device.deviceId ?? device.endpointId
    groups.set(id, [...(groups.get(id) ?? []), device])
  }
  return [...groups].map(([id, keys]) => ({
    id,
    keys,
    name: keys[0]!,
    mine: keys.some((key) => key.endpointId === deviceId)
  }))
}

function Devices({ snapshot, deviceId, request }: { snapshot: Snapshot; deviceId: string; request: DirectoryRequest }) {
  const [choice, choose] = useState<{ id: string; action: 'rename' | 'remove' }>()
  const submit = useSubmission()
  async function change(call: Parameters<DirectoryRequest>[0]) {
    const result = await request(call)
    if (result.kind !== 'ok') throw new Error('This device could not be updated.')
    choose(undefined)
  }
  return (
    <section className="bb-section">
      <h3>Devices</h3>
      <div className="bb-list">
        {listed(snapshot.devices, deviceId).map(({ id, keys, name, mine }) => {
          const Icon = deviceIcon(name.kind)
          const action = choice?.id === id ? choice.action : undefined
          const start = (next: 'rename' | 'remove') => {
            submit.clear()
            choose({ id, action: next })
          }
          return (
            <div key={id} role="group" aria-label={name.label}>
              <div className="bb-item">
                <Icon size={18} />
                <div className="bb-grow">
                  <strong>
                    <bdi>{name.label}</bdi>
                    {mine && ' (this device)'}
                  </strong>
                  <span className="bb-muted">
                    {keys.every((key) => key.suspended)
                      ? 'Signed out'
                      : keys.some((key) => key.online)
                        ? 'Online'
                        : 'Last seen ' + new Date(Math.max(...keys.map((key) => key.lastSeenMs))).toLocaleString()}
                  </span>
                </div>
                <Button variant="ghost" size="sm" disabled={submit.busy} onClick={() => start('rename')}>
                  Rename
                </Button>
                {!mine && (
                  <Button variant="ghost" size="sm" disabled={submit.busy} onClick={() => start('remove')}>
                    Remove
                  </Button>
                )}
              </div>
              {action === 'rename' && (
                <form
                  className="bb-confirm"
                  onSubmit={(event) => {
                    event.preventDefault()
                    const label = field(event.currentTarget, 'name').trim()
                    void submit.run(() => change({ kind: 'rename', endpointId: name.endpointId, label }))
                  }}
                >
                  <Input name="name" aria-label="Device name" defaultValue={name.label} maxLength={64} required />
                  <div className="bb-row">
                    <Button variant="outline" disabled={submit.busy} onClick={() => choose(undefined)}>
                      Cancel
                    </Button>
                    <Button type="submit" disabled={submit.busy}>
                      Save
                    </Button>
                  </div>
                </form>
              )}
              {action === 'remove' && (
                <div className="bb-confirm">
                  <strong>
                    <WarningIcon size={16} /> Remove <bdi>{name.label}</bdi>?
                  </strong>
                  <p>
                    It is signed out everywhere, and its shells and transfers end. To come back it has to sign in and be
                    approved again.
                  </p>
                  <div className="bb-row">
                    <Button variant="outline" disabled={submit.busy} onClick={() => choose(undefined)}>
                      Cancel
                    </Button>
                    <Button
                      variant="destructive"
                      disabled={submit.busy}
                      onClick={() => void submit.run(() => change({ kind: 'forget', endpointId: name.endpointId }))}
                    >
                      Remove device
                    </Button>
                  </div>
                </div>
              )}
            </div>
          )
        })}
      </div>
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
              This removes its access, notifications and local drafts. Work already sent to a computer continues there.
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
