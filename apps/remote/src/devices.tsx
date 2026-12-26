import { Button } from '@/components/ui/button'
import { DeviceIdentity, DeviceName, DeviceRow } from '@/components/remote/device-row'
import type { DeviceView, Permission } from '@/components/remote/remote-view'
import { SettingsGroup, SettingsNote } from '@/components/settings/settings-rows'
import { otherDevices } from '@/screens/device-list'
import { useEffect, useState } from 'react'
import { useSubmission } from './account/forms'
import type { Directory } from './connection/directory'
import type { RemoteDirectoryCall, RemoteDirectorySnapshot as Snapshot } from './contracts'

export const emptyAccount =
  'On your computer, open Settings → Remote access in ByteBite Code, sign in with this account and allow connections. It appears here by itself.'

/** Every device of the account: the computers to open, the other devices and this one. */
export function Devices({
  directory,
  snapshot,
  stale,
  open,
  working,
  connect
}: {
  directory: Directory
  snapshot: Snapshot
  /** The directory is out of reach, so nobody can say who is online. */
  stale: boolean
  open(hostId: string): void
  /** What runs and waits on a connected computer. */
  working(hostId: string): string | undefined
  connect(hostId: string, rights: Permission[]): void
}) {
  const submit = useSubmission()
  const [renaming, setRenaming] = useState(false)
  const [now, tick] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => tick(Date.now()), 60_000)
    return () => clearInterval(timer)
  }, [])
  const deviceId = directory.device.id
  const own = snapshot.devices.find((device) => device.endpointId === deviceId)
  const change = (call: RemoteDirectoryCall) =>
    void submit.run(async () => {
      const result = await directory.request(call)
      if (result.kind !== 'ok') throw new Error('This device could not be updated.')
    })
  const others = otherDevices(snapshot.devices, [deviceId], now).map((device) => {
    const { target, signedOut, first, presence } = device
    const grant = snapshot.bindings.find((b) => b.hostId === target?.endpointId && b.clientId === deviceId)
    const view: DeviceView = {
      ...device,
      online: device.online && !stale,
      status:
        stale && !signedOut
          ? 'Status unknown'
          : presence === 'Online' && target && !grant
            ? 'Online · Not connected yet'
            : [presence, presence === 'Online' && target && working(target.endpointId)].filter(Boolean).join(' · '),
      granted: grant?.scopes,
      open: grant && target ? () => open(target.endpointId) : undefined,
      connect: target?.online && !stale ? (rights) => connect(target.endpointId, rights) : undefined,
      rename: signedOut ? undefined : (label) => change({ kind: 'rename', endpointId: first.endpointId, label }),
      remove: () => change({ kind: 'forget', endpointId: first.endpointId })
    }
    return { view, computer: device.computer }
  })
  const computers = others.filter((device) => device.computer)
  const rest = others.filter((device) => !device.computer)
  const rows = (devices: typeof others) =>
    devices.map(({ view }) => <DeviceRow key={view.id} device={view} busy={submit.busy} />)
  return (
    <>
      {submit.error && (
        <p role="alert" className="px-4 text-row text-destructive">
          {submit.error}
        </p>
      )}
      <SettingsGroup title="Computers">
        {computers.length ? rows(computers) : <SettingsNote>{emptyAccount}</SettingsNote>}
        {computers.length > 0 && (
          <SettingsNote>
            To add another computer, sign in to ByteBite Code there with this account and allow connections in Settings
            → Remote access.
          </SettingsNote>
        )}
      </SettingsGroup>
      <SettingsGroup title="This device">
        <DeviceIdentity
          name={own?.label ?? directory.device.label}
          kind={own?.kind}
          online={!stale}
          status={`Signed in as ${snapshot.username}`}
          detail={
            renaming && (
              <DeviceName
                name={own?.label ?? directory.device.label}
                busy={submit.busy}
                onCancel={() => setRenaming(false)}
                onSave={(label) => {
                  setRenaming(false)
                  change({ kind: 'rename', endpointId: deviceId, label })
                }}
              />
            )
          }
        >
          {!renaming && (
            <Button size="sm" variant="outline" disabled={submit.busy} onClick={() => setRenaming(true)}>
              Rename
            </Button>
          )}
        </DeviceIdentity>
      </SettingsGroup>
      {rest.length > 0 && <SettingsGroup title="Other devices">{rows(rest)}</SettingsGroup>}
    </>
  )
}
