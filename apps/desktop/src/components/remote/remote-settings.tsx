import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { SettingsGroup, SettingsNote, SettingsRow, SwitchRow } from '@/components/settings/settings-rows'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { DeviceIdentity, DeviceName, DeviceRow } from './device-row'
import { AddDevice, RemoteSetup } from './remote-setup'
import type { RemoteView } from './remote-view'

export function Recovery({ view }: { view: RemoteView }) {
  return (
    <SettingsGroup
      title="Save your recovery code"
      description="It is the only way back into the account without your password, and it is shown once."
    >
      <SettingsRow label={<code className="select-all">{view.recovery}</code>}>
        <CopyButton text={view.recovery ?? ''} label="Copy recovery code" />
        <Button size="sm" onClick={view.saved}>
          I saved it
        </Button>
      </SettingsRow>
    </SettingsGroup>
  )
}

export function Problem({ view }: { view: RemoteView }) {
  if (!view.error) return null
  return (
    <div role="alert" className="surface-inset flex flex-wrap items-center gap-3 px-4 py-3">
      <p className="min-w-0 basis-52 grow text-row text-destructive wrap-anywhere">{view.error}</p>
      <Button size="sm" variant="outline" disabled={view.busy} onClick={view.refresh}>
        Try again
      </Button>
      {view.reset && (
        <Button size="sm" variant="outline" disabled={view.busy} onClick={view.reset}>
          Clear saved sign-in
        </Button>
      )}
    </div>
  )
}

function ThisComputer({ view }: { view: RemoteView }) {
  const [renaming, setRenaming] = useState(false)
  const { computer, startup } = view
  return (
    <SettingsGroup title="This computer">
      <DeviceIdentity
        {...computer}
        detail={
          renaming && (
            <DeviceName
              name={computer.name}
              busy={view.busy}
              onCancel={() => setRenaming(false)}
              onSave={(name) => {
                setRenaming(false)
                computer.rename(name)
              }}
            />
          )
        }
      >
        {!renaming && (
          <Button size="sm" variant="outline" disabled={view.busy} onClick={() => setRenaming(true)}>
            Rename
          </Button>
        )}
      </DeviceIdentity>
      <SwitchRow
        label="Allow connections to this computer"
        description={
          computer.allowed
            ? 'Turning this off disconnects other devices and ends their shells and transfers. Agents keep working here.'
            : 'Your other devices can’t open this computer.'
        }
        checked={computer.allowed}
        disabled={computer.allowBusy}
        onChange={computer.allow}
      />
      {startup && (
        <SwitchRow
          label="Open ByteBite Code at sign-in"
          description="Other devices can only connect while it is open."
          checked={startup.on}
          disabled={startup.busy}
          onChange={startup.change}
        />
      )}
      {computer.message && <SettingsNote>{computer.message}</SettingsNote>}
    </SettingsGroup>
  )
}

function Devices({ view }: { view: RemoteView }) {
  const [adding, setAdding] = useState(false)
  return (
    <SettingsGroup
      title="Your devices"
      action={
        <Button size="sm" variant="secondary" aria-expanded={adding} onClick={() => setAdding(!adding)}>
          {adding ? 'Hide' : 'Add device'}
        </Button>
      }
    >
      {adding && (
        <div className="px-4 py-3">
          <AddDevice server={view.server} />
        </div>
      )}
      {view.requests.map((request) => (
        <SettingsRow
          key={request.id}
          label={
            <>
              <bdi>{request.name}</bdi> wants to use this computer
            </>
          }
          description="Compare the number on both devices before you allow it."
        >
          <Button size="sm" onClick={request.review}>
            Review
          </Button>
        </SettingsRow>
      ))}
      {view.devices.map((device) => (
        <DeviceRow key={device.id} device={device} busy={view.busy} />
      ))}
      {!view.devices.length && !adding && (
        <SettingsNote>
          {view.listed
            ? 'No other devices yet. Add your phone or another computer.'
            : 'Your devices can’t be loaded right now.'}
        </SettingsNote>
      )}
    </SettingsGroup>
  )
}

function Activity({ view }: { view: RemoteView }) {
  if (!view.activity.length) return null
  return (
    <SettingsGroup title="In use from other devices">
      {view.activity.map((item) => {
        const action = item.kind === 'terminal' ? 'End shell' : 'Cancel transfer'
        const state = item.progress != null ? `${item.progress}%` : item.attached ? 'Attached' : 'Detached'
        return (
          <SettingsRow
            key={item.id}
            label={<bdi>{item.label}</bdi>}
            description={`${item.device} · ${item.kind === 'terminal' ? 'Shell' : 'File transfer'} · ${state}`}
          >
            <Button
              variant="outline"
              size="sm"
              aria-label={`${action} · ${item.label}`}
              disabled={view.busy}
              onClick={item.stop}
            >
              {action}
            </Button>
          </SettingsRow>
        )
      })}
    </SettingsGroup>
  )
}

function Account({ view }: { view: RemoteView }) {
  const [confirm, setConfirm] = useState(false)
  return (
    <SettingsGroup title="Account">
      <SettingsRow
        label={<bdi>{view.username ?? 'Saved sign-in'}</bdi>}
        description={
          confirm
            ? 'This computer disconnects in both directions and has to be approved again later. Your sessions stay here.'
            : view.server
        }
      >
        {confirm ? (
          <>
            <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
              Cancel
            </Button>
            <Button size="sm" variant="destructive" disabled={view.busy} onClick={view.signOut}>
              Sign out
            </Button>
          </>
        ) : (
          <Button size="sm" variant="outline" disabled={view.busy} onClick={() => setConfirm(true)}>
            Sign out…
          </Button>
        )}
      </SettingsRow>
    </SettingsGroup>
  )
}

/** Remote access from sign-in to the device list. Settings and the devices dialog show the same thing. */
export function RemoteSettings({ view }: { view: RemoteView }) {
  if (view.recovery)
    return (
      <>
        <Recovery view={view} />
        <Problem view={view} />
      </>
    )
  if (view.stage === 'loading')
    return (
      <>
        <Problem view={view} />
        {!view.error && (
          <SettingsGroup title="This computer">
            <SettingsNote>Checking your devices…</SettingsNote>
          </SettingsGroup>
        )}
      </>
    )
  if (view.stage !== 'ready')
    return (
      <>
        <Problem view={view} />
        <RemoteSetup view={view} />
      </>
    )
  return (
    <>
      <Problem view={view} />
      <ThisComputer view={view} />
      <Devices view={view} />
      <Activity view={view} />
      <Account view={view} />
    </>
  )
}
