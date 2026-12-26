import { Button } from '@/components/ui/button'
import { ChoiceRow, SettingsGroup, SettingsRow } from '@/components/settings/settings-rows'
import { useState } from 'react'
import { useSubmission } from './account/forms'
import { GoogleAccount } from './account/google'
import type { Directory } from './connection/directory'
import type { RemoteDirectorySnapshot as Snapshot } from './contracts'
import { Notifications } from './notifications'

const themes = { system: 'System', light: 'Light', dark: 'Dark' }

export function Settings({
  directory,
  snapshot,
  signOut
}: {
  directory: Directory
  snapshot: Snapshot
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
      {submit.error && (
        <p role="alert" className="px-4 text-row text-destructive">
          {submit.error}
        </p>
      )}
      <Notifications request={request} />
      <SettingsGroup title="Appearance">
        <ChoiceRow
          label="Theme"
          description="Used on every browser signed in to this account."
          options={themes}
          disabled={submit.busy}
          value={snapshot.theme in themes ? (snapshot.theme as keyof typeof themes) : null}
          onChange={(value) => void submit.run(() => theme(value))}
        />
      </SettingsGroup>
      <SettingsGroup title="Account">
        <SettingsRow
          label={<bdi>{snapshot.username}</bdi>}
          description={
            confirm
              ? 'This browser loses its access, notifications and unsent drafts. Work already sent to a computer continues there.'
              : location.origin
          }
        >
          {confirm ? (
            <>
              <Button size="sm" variant="ghost" disabled={submit.busy} onClick={() => setConfirm(false)}>
                Cancel
              </Button>
              <Button size="sm" variant="destructive" disabled={submit.busy} onClick={() => void submit.run(signOut)}>
                Sign out
              </Button>
            </>
          ) : (
            <Button size="sm" variant="outline" onClick={() => setConfirm(true)}>
              Sign out…
            </Button>
          )}
        </SettingsRow>
        <GoogleAccount request={request} />
      </SettingsGroup>
    </>
  )
}
