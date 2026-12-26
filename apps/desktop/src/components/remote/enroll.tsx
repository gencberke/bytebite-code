import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type { EnrollmentView } from './remote-view'

/** Step one: the account every device of its owner shares. */
export function Enroll({
  view,
  server,
  name,
  initialRegister = false
}: {
  view: EnrollmentView
  server: string
  name: string
  /** Opens on creating an account, for someone who is new here. */
  initialRegister?: boolean
}) {
  const [register, setRegister] = useState(initialRegister)
  const [error, setError] = useState('')
  const google = view.google === 'opening' || view.google === 'code'
  const { cancelGoogle, checkGoogle } = view
  const [editing, setEditing] = useState(!server)
  const password = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (server) checkGoogle(server)
    return cancelGoogle
  }, [server, cancelGoogle, checkGoogle])
  useEffect(() => {
    if (view.error) password.current?.focus()
  }, [view.error])
  return (
    <form
      className="flex flex-col gap-3 text-row"
      onSubmit={(event) => {
        event.preventDefault()
        const form = event.currentTarget
        const data = new FormData(form)
        const field = (key: string) => String(data.get(key) ?? '')
        const origin = editing ? field('origin') : server
        if (google) {
          if (view.google !== 'code') return
          setError('')
          view.finishGoogle(origin, name, field('code'))
          return
        }
        const username = field('username').trim()
        const secret = field('password')
        const bytes = new TextEncoder().encode(secret).length
        if (!/^[a-zA-Z0-9_.-]{3,32}$/.test(username))
          return setError('Use 3–32 letters A–Z, digits, underscores, dots or hyphens for your username.')
        if (bytes < 12 || bytes > 256) return setError('Use a password with at least 12 characters.')
        setError('')
        if (password.current) password.current.value = ''
        view.enable({ origin, username, label: name, password: secret, register })
      }}
    >
      {editing ? (
        <label className="flex flex-col gap-1">
          Server address
          <Input
            name="origin"
            type="url"
            required
            placeholder="https://"
            defaultValue={server}
            autoComplete="off"
            disabled={view.busy}
            onChange={() => view.cancelGoogle()}
            onBlur={(event) => view.checkGoogle(event.currentTarget.value)}
          />
        </label>
      ) : (
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          <span className="min-w-0 truncate" title={server}>
            {server}
          </span>
          <Button size="xs" variant="ghost" disabled={view.busy} onClick={() => setEditing(true)}>
            Change server
          </Button>
        </div>
      )}
      {view.busy && google ? (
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
              ref={password}
              name="password"
              type="password"
              required
              autoComplete={register ? 'new-password' : 'current-password'}
            />
            {register && <span className="text-xs text-muted-foreground">At least 12 characters</span>}
          </label>
        </>
      )}
      {(error || view.error) && (
        <p role="alert" className="text-xs text-destructive">
          {error || view.error}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button type="submit" disabled={view.busy || view.google === 'opening'}>
          {view.busy ? (register ? 'Creating account…' : 'Signing in…') : register ? 'Create account' : 'Sign in'}
        </Button>
        {google ? (
          <Button
            variant="ghost"
            onClick={() => {
              view.cancelGoogle()
              setError('')
            }}
          >
            Cancel Google sign-in
          </Button>
        ) : (
          <>
            <Button
              variant="ghost"
              disabled={view.busy}
              onClick={() => {
                setRegister(!register)
                setError('')
              }}
            >
              {register ? 'I have an account' : 'Create an account'}
            </Button>
            {!register && view.google === 'available' && (
              <Button
                variant="outline"
                disabled={view.busy}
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
  )
}
