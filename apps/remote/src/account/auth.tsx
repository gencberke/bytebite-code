import { useFormViewport } from './form-viewport'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { useState } from 'react'
import { ArrowLeftIcon, ArrowRightIcon, ExternalLinkIcon } from '@/components/ui/icons'
import { requestDirectory } from '../connection/directory'
import type { RemoteDirectoryCall } from '../contracts'
import { field, takePassword, takeSecret, useSubmission } from './forms'
import { GoogleCode, useGoogle } from './google'
import './account.css'

type Mode = 'login' | 'register' | 'recover'
type AuthProps = {
  pairing: boolean
  authenticate(credentials: RemoteDirectoryCall, label: string): Promise<void>
}

function credentials(form: HTMLFormElement, mode: Mode): RemoteDirectoryCall {
  const username = field(form, 'username').trim()
  if (!/^[A-Za-z0-9_.-]{3,32}$/.test(username))
    throw new Error('Use 3–32 letters A–Z, digits, underscores, dots or hyphens for your username.')
  if (mode === 'recover') {
    const code = field(form, 'recoveryCode').trim()
    if (!code) throw new Error('Enter the recovery code you saved when you set up your account.')
    const newPassword = takePassword(form, 'newPassword')
    return { kind: 'recover', username, newPassword, recoveryCode: takeSecret(form, 'recoveryCode').trim() }
  }
  return { kind: mode, username, password: takePassword(form) }
}

function PasswordFields({ mode }: { mode: Mode }) {
  return (
    <>
      <label className="bba-field">
        Username
        <Input
          name="username"
          autoComplete="username"
          autoCapitalize="none"
          spellCheck={false}
          autoCorrect="off"
          maxLength={32}
          required
        />
      </label>
      {mode === 'recover' && (
        <label className="bba-field">
          Recovery code
          <Input name="recoveryCode" type="password" autoComplete="off" required />
        </label>
      )}
      <label className="bba-field">
        {mode === 'recover' ? 'New password' : 'Password'}
        <Input
          name={mode === 'recover' ? 'newPassword' : 'password'}
          type="password"
          autoComplete={mode === 'login' ? 'current-password' : 'new-password'}
          placeholder={mode === 'login' ? undefined : '12–256 bytes'}
          required
        />
      </label>
    </>
  )
}

export function Auth({ pairing, authenticate }: AuthProps) {
  const viewport = useFormViewport()
  const [mode, setMode] = useState<Mode>('login')
  const google = useGoogle(requestDirectory)
  const submit = useSubmission()
  function switchMode(next: Mode) {
    google.cancel()
    submit.clear()
    setMode(next)
  }
  async function signIn(form: HTMLFormElement) {
    const label = field(form, 'label').trim()
    if (!label || Array.from(label).length > 64 || /[\p{Cc}\u202a-\u202e\u2066-\u2069]/u.test(label))
      throw new Error('Enter a device name up to 64 characters without control characters.')
    const call = google.url ? google.finish(form) : credentials(form, mode)
    await authenticate(call, label)
  }
  const title =
    mode === 'recover'
      ? 'Recover account'
      : mode === 'register'
        ? 'Create account'
        : google.url
          ? 'Confirm Google sign-in'
          : pairing
            ? 'Sign in to pair'
            : 'Sign in'
  return (
    <div className="bba-viewport" style={viewport}>
      <section className="bba-auth" aria-labelledby="bba-title">
        <div className="bba-brand">
          <img width="32" height="32" src="/icon.png" alt="" />
          <span>ByteBite Code</span>
          <span className="bb-muted">Remote</span>
        </div>
        <header className="bba-heading">
          <h1 id="bba-title" className="text-title">
            {title}
          </h1>
          {mode === 'recover' ? (
            <p className="bba-note">
              Resetting your password signs out all devices, removes pairings and unlinks Google. Save the new recovery
              code after signing in.
            </p>
          ) : mode === 'register' ? (
            <p className="bba-note bb-muted">Use this account on your computer and every device you pair with it.</p>
          ) : (
            !google.url && (
              <p className="bba-note bb-muted">
                {pairing
                  ? 'Use the same account as the computer that showed the pairing code.'
                  : 'Use the account you set up for remote access on your computer.'}
              </p>
            )
          )}
        </header>
        <form
          className="bba-form"
          onSubmit={(event) => {
            event.preventDefault()
            const form = event.currentTarget
            void submit.run(() => signIn(form))
          }}
        >
          {google.url ? <GoogleCode url={google.url} /> : <PasswordFields key={mode} mode={mode} />}
          <label className="bba-field">
            Device name
            <Input
              name="label"
              aria-describedby="bba-label-hint"
              autoComplete="off"
              required
              defaultValue={
                /iPhone|Android.+Mobile/i.test(globalThis.navigator?.userAgent ?? '') ? 'My phone' : 'Web browser'
              }
            />
          </label>
          <span id="bba-label-hint" className="bba-hint bb-muted">
            Shown on your computer when you pair.
          </span>
          {(submit.error || google.expired) && (
            <p className="bb-error" role="alert">
              {submit.error || 'The Google code expired. Try again.'}
            </p>
          )}
          <Button size="lg" type="submit" disabled={submit.busy}>
            {submit.busy
              ? 'Please wait…'
              : mode === 'recover'
                ? 'Reset password'
                : mode === 'register'
                  ? 'Create account'
                  : 'Sign in'}
            {!submit.busy && <ArrowRightIcon size={16} aria-hidden="true" />}
          </Button>
          {mode === 'login' && !google.url && google.enabled && (
            <Button
              variant="outline"
              type="button"
              disabled={submit.busy}
              title="Use a Google account already linked to ByteBite Code"
              onClick={() => void submit.run(() => google.begin(null))}
            >
              Continue with Google <ExternalLinkIcon size={15} aria-hidden="true" />
            </Button>
          )}
        </form>
        <div className="bba-navigation">
          {mode === 'login' && !google.url ? (
            <>
              <Button
                variant="link"
                className="px-0"
                type="button"
                disabled={submit.busy}
                onClick={() => switchMode('register')}
              >
                Create account
              </Button>
              <Button
                variant="link"
                className="px-0"
                type="button"
                disabled={submit.busy}
                onClick={() => switchMode('recover')}
              >
                Recover account
              </Button>
            </>
          ) : (
            <Button
              variant="link"
              className="px-0"
              type="button"
              disabled={submit.busy}
              onClick={() => switchMode('login')}
            >
              <ArrowLeftIcon size={14} aria-hidden="true" />
              {google.url ? 'Cancel Google sign-in' : 'Back to sign in'}
            </Button>
          )}
        </div>
      </section>
    </div>
  )
}
