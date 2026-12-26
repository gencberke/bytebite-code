import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { SettingsGroup } from '@/components/settings/settings-rows'
import type { HostView } from './remote-view'

type EnrollmentView = Pick<
  HostView,
  'busy' | 'google' | 'cancelGoogle' | 'checkGoogle' | 'beginGoogle' | 'finishGoogle' | 'enable'
>
export function Enroll({
  view,
  origin,
  outgoing = false
}: {
  view: EnrollmentView
  origin: string
  outgoing?: boolean
}) {
  const [register, setRegister] = useState(false)
  const [error, setError] = useState('')
  const google = view.google === 'opening' || view.google === 'code'
  const { cancelGoogle } = view
  useEffect(() => cancelGoogle, [cancelGoogle])
  return (
    <SettingsGroup
      title={
        register ? 'Create an account' : outgoing ? 'Sign in to pair a computer' : 'Sign in to allow incoming access'
      }
      description="Use the same trusted server on each device. You can keep working locally without an account."
    >
      <form
        className="flex flex-col gap-3 px-4 py-3 text-row"
        onSubmit={(event) => {
          event.preventDefault()
          const form = event.currentTarget
          const data = new FormData(form)
          const field = (key: string) => String(data.get(key) ?? '')
          const label = field('label').trim()
          if (!label || new TextEncoder().encode(label).length > 64)
            return setError('Enter a computer name up to 64 bytes long.')
          if (google) {
            if (view.google !== 'code') return
            setError('')
            view.finishGoogle(field('origin'), label, field('code'))
            return
          }
          const username = field('username').trim()
          const password = field('password')
          const bytes = new TextEncoder().encode(password).length
          if (!/^[a-zA-Z0-9_.-]{3,32}$/.test(username))
            return setError('Use 3–32 letters A–Z, digits, underscores, dots or hyphens for your username.')
          if (bytes < 12 || bytes > 256) return setError('Use a password between 12 and 256 bytes.')
          setError('')
          form.querySelector<HTMLInputElement>('input[type="password"]')!.value = ''
          view.enable({ origin: field('origin'), username, label, password, register })
        }}
      >
        <label className="flex flex-col gap-1">
          Server address
          <Input
            name="origin"
            type="url"
            required
            placeholder="https://"
            defaultValue={origin}
            autoComplete="off"
            disabled={!!view.busy}
            onChange={() => view.cancelGoogle()}
            onBlur={(event) => view.checkGoogle(event.currentTarget.value)}
          />
        </label>
        <label className="flex flex-col gap-1">
          {outgoing ? 'Name of this device' : 'Computer name'}
          <Input name="label" maxLength={64} required autoComplete="off" />
        </label>
        {view.busy === 'googleEnable' ? (
          <p role="status">Verifying your Google code…</p>
        ) : google ? (
          view.google === 'code' ? (
            <label className="flex flex-col gap-1">
              Enter the 8-digit code from your browser
              <Input name="code" inputMode="numeric" pattern="[0-9]{8}" maxLength={8} required autoComplete="off" />
            </label>
          ) : (
            <p role="status">Opening Google in your browser…</p>
          )
        ) : (
          <>
            <label className="flex flex-col gap-1">
              Username
              <Input name="username" required autoComplete="username" autoCapitalize="none" spellCheck={false} />
            </label>
            <label className="flex flex-col gap-1">
              Password
              <Input
                name="password"
                type="password"
                required
                autoComplete={register ? 'new-password' : 'current-password'}
              />
            </label>
          </>
        )}
        {error && (
          <p role="alert" className="text-xs text-destructive">
            {error}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button type="submit" disabled={!!view.busy || view.google === 'opening'}>
            {view.busy === 'enable' || view.busy === 'googleEnable'
              ? 'Connecting…'
              : register
                ? outgoing
                  ? 'Create account'
                  : 'Create account and turn on'
                : outgoing
                  ? 'Sign in'
                  : 'Sign in and turn on'}
          </Button>
          {google ? (
            <Button
              variant="ghost"
              onClick={() => {
                view.cancelGoogle(true)
                setError('')
              }}
            >
              Cancel Google sign-in
            </Button>
          ) : (
            <>
              <Button
                variant="ghost"
                disabled={!!view.busy}
                onClick={() => {
                  setRegister(!register)
                  setError('')
                }}
              >
                {register ? 'Use existing account' : 'Create account'}
              </Button>
              {!register && view.google === 'available' && (
                <Button
                  variant="outline"
                  disabled={!!view.busy}
                  onClick={() => {
                    setError('')
                    view.beginGoogle()
                  }}
                >
                  Continue with Google
                </Button>
              )}
            </>
          )}
        </div>
        {!register && view.google && (
          <p className="text-xs text-muted-foreground">Use an existing account linked to Google in your browser.</p>
        )}
      </form>
    </SettingsGroup>
  )
}
