import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { useEffect, useRef, useState } from 'react'
import { ExternalLinkIcon } from '@/components/ui/icons'
import type { DirectoryRequest } from '../connection/directory'
import { takePassword, takeSecret, useSubmission } from './forms'
import './account.css'

function authorizationUrl(address: string) {
  let url: URL
  try {
    url = new URL(address)
  } catch {
    throw new Error('Invalid Google sign-in address.')
  }
  if (
    url.protocol !== 'https:' ||
    url.host !== 'accounts.google.com' ||
    url.pathname !== '/o/oauth2/v2/auth' ||
    url.username ||
    url.password ||
    url.hash
  )
    throw new Error('Invalid Google sign-in address.')
  return url.href
}

export function useGoogle(request: DirectoryRequest) {
  const [status, setStatus] = useState({ enabled: false, linked: false })
  const [url, setUrl] = useState('')
  const [expired, setExpired] = useState(false)
  const pending = useRef<{ secret: string; expires: number } | null>(null)
  const revision = useRef(0)
  const timer = useRef<number | undefined>(undefined)

  useEffect(() => {
    let active = true
    void request({ kind: 'googleStatus' })
      .then((result) => {
        if (active && result.kind === 'googleStatus') setStatus({ enabled: result.enabled, linked: result.linked })
      })
      .catch(() => {
        // Google is optional. Password sign-in still works on older servers.
      })
    return () => {
      active = false
      revision.current++
      pending.current = null
      window.clearTimeout(timer.current)
    }
  }, [request])

  function cancel() {
    revision.current++
    window.clearTimeout(timer.current)
    pending.current = null
    setUrl('')
    setExpired(false)
  }

  async function begin(linkPassword: string | null) {
    cancel()
    const generation = revision.current
    const reply = await request({ kind: 'googleBegin', linkPassword })
    if (generation !== revision.current) return
    if (reply.kind !== 'googleAuthorization' || !reply.pollSecret || !(reply.expiresAtMs > Date.now())) {
      throw new Error('Could not start Google sign-in. Try again.')
    }
    const target = authorizationUrl(reply.url)
    pending.current = { secret: reply.pollSecret, expires: reply.expiresAtMs }
    setUrl(target)
    timer.current = window.setTimeout(() => {
      cancel()
      setExpired(true)
    }, reply.expiresAtMs - Date.now())
    // Some browsers require a fresh user gesture after the network round trip.
    // The visible link below opens the very same request without generating a new code.
    try {
      window.open(target, '_blank', 'noopener,noreferrer')
    } catch {
      // A blocked popup must not expose the OAuth URL in an error.
    }
  }

  function finish(form: HTMLFormElement) {
    const code = takeSecret(form, 'code').trim()
    const flow = pending.current
    cancel()
    if (!flow || flow.expires <= Date.now()) throw new Error('The code expired. Start again.')
    if (!/^\d{8}$/.test(code)) throw new Error('Start again and enter the 8-digit code from Google sign-in.')
    return { kind: 'googleFinish' as const, pollSecret: flow.secret, code }
  }

  return {
    ...status,
    url,
    expired,
    begin,
    finish,
    cancel,
    setLinked: (linked: boolean) => setStatus({ ...status, linked })
  }
}

export function GoogleCode({ url }: { url: string }) {
  return (
    <>
      <p className="bba-note bb-muted">
        Finish in your browser, then enter the code here.{' '}
        <a className="bb-link" href={url} target="_blank" rel="noopener noreferrer">
          Open Google <ExternalLinkIcon size={13} aria-hidden="true" />
        </a>
      </p>
      <label className="bba-field">
        Confirmation code
        <Input
          className="font-mono tabular-nums"
          name="code"
          required
          inputMode="numeric"
          autoComplete="one-time-code"
          pattern="[0-9]{8}"
          maxLength={8}
          placeholder="8 digits"
        />
      </label>
    </>
  )
}

export function GoogleAccount({ request }: { request: DirectoryRequest }) {
  const google = useGoogle(request)
  const submit = useSubmission()
  const [editing, setEditing] = useState(false)
  const [notice, setNotice] = useState('')
  if (!google.enabled && !google.linked) return null
  const action = google.linked ? 'Unlink Google' : 'Link Google'
  async function save(form: HTMLFormElement) {
    if (!google.linked && !google.url) return google.begin(takePassword(form))
    const result = await request(
      google.linked ? { kind: 'googleUnlink', password: takePassword(form) } : google.finish(form)
    )
    if (result.kind !== 'ok') throw new Error('Google could not confirm this change. Please start again.')
    google.setLinked(!google.linked)
    setNotice(google.linked ? 'Google sign-in removed.' : 'Google sign-in is now available.')
    setEditing(false)
  }
  return (
    <section className="bba-google" aria-label="Google sign-in">
      <div className="bba-row">
        <strong>Google sign-in</strong>
        {!editing && (
          <Button
            variant="outline"
            type="button"
            onClick={() => {
              setNotice('')
              setEditing(true)
            }}
          >
            {action}
          </Button>
        )}
      </div>
      {notice && (
        <p role="status" className="bba-note bb-muted">
          {notice}
        </p>
      )}
      {editing && (
        <form
          className="bba-form"
          onSubmit={(event) => {
            event.preventDefault()
            const form = event.currentTarget
            void submit.run(() => save(form))
          }}
        >
          {google.url ? (
            <GoogleCode url={google.url} />
          ) : (
            <>
              <p className="bba-note bb-muted">
                {google.linked
                  ? 'Confirm your password to remove Google sign-in. You can still sign in with your username and password.'
                  : 'Confirm your password, then choose your Google account in the browser.'}
              </p>
              <label className="bba-field">
                Account password
                <Input type="password" name="password" autoComplete="current-password" required />
              </label>
            </>
          )}
          {(submit.error || google.expired) && (
            <p className="bb-error" role="alert">
              {submit.error || 'The code expired. Try again.'}
            </p>
          )}
          <div className="bba-actions">
            <Button variant={google.linked ? 'destructive' : 'default'} type="submit" disabled={submit.busy}>
              {submit.busy
                ? 'Please wait…'
                : google.url
                  ? 'Confirm link'
                  : google.linked
                    ? 'Unlink Google'
                    : 'Continue with Google'}
            </Button>
            <Button
              variant="outline"
              disabled={submit.busy}
              type="button"
              onClick={() => {
                google.cancel()
                submit.clear()
                setEditing(false)
              }}
            >
              Cancel
            </Button>
          </div>
        </form>
      )}
    </section>
  )
}
