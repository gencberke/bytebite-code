import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Enroll } from './enroll'
import { SettingsGroup, SettingsNote, SettingsRow } from '@/components/settings/settings-rows'
import { ConnectComputer } from './environment'
import { Invitation, PairDevice } from './pair-device'
import { hostLabel, permissions, type HostView } from './remote-view'

function ConfirmAction({
  label,
  description,
  onConfirm,
  disabled
}: {
  label: string
  description: string
  onConfirm(): void
  disabled: boolean
}) {
  const [confirm, setConfirm] = useState(false)
  if (!confirm)
    return (
      <Button size="sm" variant="outline" disabled={disabled} onClick={() => setConfirm(true)}>
        {label}
      </Button>
    )
  return (
    <div className="flex flex-wrap items-center gap-2">
      <p className="basis-full text-xs text-status-warning-text">{description}</p>
      <Button size="sm" variant="outline" onClick={() => setConfirm(false)}>
        Cancel
      </Button>
      <Button
        size="sm"
        variant="destructive"
        disabled={disabled}
        onClick={() => {
          setConfirm(false)
          onConfirm()
        }}
      >
        Confirm {label.toLowerCase()}
      </Button>
    </div>
  )
}

export function RemoteSettings({
  view,
  clientOrigin,
  onConnect
}: {
  view: HostView
  clientOrigin: string
  onConnect(origin: string): Promise<void>
}) {
  const busy = !!view.busy
  return (
    <>
      <SettingsGroup
        title="This computer"
        description="Keep ByteBite Code open to accept connections. Turning off disconnects devices and stops remote shells and transfers. Agent work continues locally."
      >
        <SettingsRow
          label={view.label || 'Incoming access'}
          description={view.mode === 'unknown' && view.enabled ? 'Access status unknown' : hostLabel(view)}
        >
          {view.enabled ? (
            <Button variant="destructive" size="sm" disabled={view.busy === 'disable'} onClick={view.disable}>
              Turn off remote access
            </Button>
          ) : (
            view.key && (
              <Button size="sm" onClick={view.resume} disabled={busy}>
                Turn on remote access
              </Button>
            )
          )}
        </SettingsRow>
        {view.key && (
          <SettingsRow
            label={
              <bdi>
                {view.username} · {view.origin}
              </bdi>
            }
            description={<span className="select-text">{view.key}</span>}
          >
            <ConfirmAction
              label="Sign out"
              description="Disconnect this computer and remove its local remote sign-in."
              disabled={busy || !!view.registration}
              onConfirm={view.signOut}
            />
          </SettingsRow>
        )}
        {!view.key && (view.mode === 'unavailable' || view.message) && (
          <SettingsRow label="Reset remote sign-in">
            <ConfirmAction
              label="Sign out"
              description="Clear the saved remote sign-in for this computer."
              disabled={busy || !!view.registration}
              onConfirm={view.signOut}
            />
          </SettingsRow>
        )}
        {view.registration && !view.recovery && (
          <SettingsNote>
            Waiting for the account registration result for {view.registration.username} at {view.registration.origin}.
            Keep this window open for your recovery code.
          </SettingsNote>
        )}
        {view.message && <SettingsNote>{view.message}</SettingsNote>}
        {(view.error || (view.mode === 'unknown' && view.enabled) || view.mode === 'unavailable') && (
          <SettingsRow
            label={
              <span role="alert" className="text-destructive">
                {view.error || 'Remote status is unavailable.'}
              </span>
            }
          >
            <Button size="sm" variant="outline" disabled={busy} onClick={view.refresh}>
              Retry status
            </Button>
          </SettingsRow>
        )}
        {!!view.revocations && (
          <SettingsNote>
            Revocations awaiting server confirmation · {view.revocations}. Local access is blocked.{' '}
            {view.mode === 'off' && 'Sync resumes the next time you turn on remote access.'}
          </SettingsNote>
        )}
      </SettingsGroup>
      {view.recovery && (
        <SettingsGroup
          title="Save your recovery code"
          description="Keep this code somewhere private. You cannot view it again after dismissal."
        >
          {view.registration && (
            <SettingsNote>
              {view.registration.username} · {view.registration.origin}
            </SettingsNote>
          )}
          <SettingsRow label={<code className="select-all">{view.recovery}</code>}>
            <Button size="sm" variant="secondary" onClick={view.dismissRecovery}>
              I saved it
            </Button>
          </SettingsRow>
        </SettingsGroup>
      )}
      {view.requests.map((request) => (
        <PairDevice
          key={JSON.stringify([request.id, request.key, request.digits, request.requested])}
          request={request}
          busy={busy}
        />
      ))}
      {!!view.activity.length && (
        <SettingsGroup
          title="Remote activity"
          description="Shells run as your OS user, including outside the workspace. Stopping a transfer cancels the remaining bytes."
        >
          {view.activity.map((item) => (
            <SettingsRow
              key={item.id}
              label={<bdi>{item.label}</bdi>}
              description={
                <>
                  {item.device} · {item.kind} ·{' '}
                  {item.progress != null ? item.progress + '%' : item.attached ? 'Attached' : 'Detached'}
                </>
              }
            >
              <Button
                variant="destructive"
                size="sm"
                aria-label={`${item.kind === 'terminal' ? 'End shell' : 'Cancel transfer'} · ${item.label}`}
                disabled={busy}
                onClick={item.stop}
              >
                {item.kind === 'terminal' ? 'End shell' : 'Cancel transfer'}
              </Button>
            </SettingsRow>
          ))}
        </SettingsGroup>
      )}
      {!view.key && !view.registration && view.mode === 'off' && (
        <Enroll view={view} origin={view.origin || clientOrigin} />
      )}
      {view.live && (
        <SettingsGroup
          title="Pair a device"
          description="Only devices signed in to your account can request access. You’ll review their permissions here."
        >
          <SettingsRow label="One-time pairing code" description="Valid for two minutes.">
            <Button size="sm" variant="secondary" disabled={busy || !!view.requests.length} onClick={view.invite}>
              {view.invitation ? 'Replace code' : 'Create code'}
            </Button>
          </SettingsRow>
          {view.invitation && (
            <Invitation key={view.invitation.code} invitation={view.invitation} origin={view.origin} />
          )}
        </SettingsGroup>
      )}
      {view.key && (
        <SettingsGroup title="Paired devices" description="Revoke access to disconnect a device from this computer.">
          {!view.paired.length && <SettingsNote>No devices paired.</SettingsNote>}
          {view.paired.map((device) => (
            <SettingsRow
              key={device.id}
              label={
                <>
                  <bdi>{device.label}</bdi>
                  {device.connected && ' · Connected'}
                </>
              }
              description={
                <>
                  <span className="select-text">{device.id}</span>
                  <br />
                  {device.rights.map((scope) => permissions[scope]).join(' · ')}
                </>
              }
            >
              <Button
                variant="outline"
                size="sm"
                aria-label={`Revoke access for ${device.label}`}
                disabled={busy}
                onClick={device.revoke}
              >
                Revoke
              </Button>
            </SettingsRow>
          ))}
        </SettingsGroup>
      )}
      {!!view.devices.length && (
        <SettingsGroup
          title="Account devices"
          description="Suspend a lost device across your account. This requires a connection to the server."
        >
          {view.devices.map((device) => (
            <SettingsRow
              key={device.id}
              label={
                <>
                  <bdi>{device.label}</bdi> · {device.role}
                </>
              }
              description={
                <>
                  {device.suspended
                    ? 'Suspended'
                    : !view.live
                      ? 'Status unknown'
                      : device.online
                        ? 'Online'
                        : 'Offline'}{' '}
                  · <span className="select-text">{device.id}</span>
                </>
              }
            >
              {!device.suspended && (
                <ConfirmAction
                  label="Suspend"
                  description="This device will lose access across your account."
                  onConfirm={device.suspend}
                  disabled={!view.live || busy}
                />
              )}
            </SettingsRow>
          ))}
        </SettingsGroup>
      )}
      <SettingsGroup title="Another computer">
        <div className="px-4 py-3">
          <ConnectComputer origin={clientOrigin || view.origin} onConnect={onConnect} />
        </div>
      </SettingsGroup>
    </>
  )
}
