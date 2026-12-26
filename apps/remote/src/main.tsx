import { Button } from '@/components/ui/button'
import { createRoot } from 'react-dom/client'
import { useEffect, useState } from 'react'
import { Copy, KeyRound, LoaderCircle, ShieldAlert } from 'lucide-react'
import { Auth } from './account/auth'
import { Directory, DirectoryError, prove, requestDirectory } from './connection/directory'
import { ConnectionModuleError, createDevice, eraseDevice, prepareDevice, restoreDevice } from './connection/device'
import type { RemoteDirectoryCall } from './contracts'
import { ClearBoundary } from './startup'
import { clearNotifications, parseNotice } from './notifications'
import { parsePairLink } from './pairing/pair-link'
import { Center, Remote } from './remote'
import '@/app/fonts'
import { TooltipProvider } from '@/components/ui/tooltip'
import './web.css'

const pair = parsePairLink(location.href)
const notice = parseNotice(Object.fromEntries(new URLSearchParams(location.hash.slice(1))))
if (location.hash) history.replaceState(null, '', '/')
document.documentElement.classList.toggle('dark', matchMedia('(prefers-color-scheme: dark)').matches)
const root = createRoot(document.getElementById('root')!)

function Recovery({ code, warning, done }: { code: string; warning?: string; done: () => void }) {
  const [copy, setCopy] = useState('Copy code')
  async function save() {
    try {
      await navigator.clipboard.writeText(code)
      setCopy('Copied')
    } catch {
      setCopy('Select the code to copy it')
    }
  }
  return (
    <Center>
      <KeyRound size={23} />
      <h1>Save your recovery code</h1>
      <p className="bb-muted">
        Keep this code in a password manager. Anyone with the code and your username can reset your password. It will
        only be shown once.
      </p>
      <code className="bb-secret">{code}</code>
      <Button variant="outline" type="button" onClick={() => void save()} className="bb-link">
        <Copy size={14} />
        {copy}
      </Button>
      {warning && (
        <p className="bb-error" role="alert">
          {warning}
        </p>
      )}
      <Button type="button" onClick={done} className="bb-button primary bb-wide">
        I saved it
      </Button>
    </Center>
  )
}

function Application() {
  const [directory, setDirectory] = useState<Directory | null>()
  const [recovery, showRecovery] = useState<string>()
  const [warning, warn] = useState<string>()
  const [failure, fail] = useState<'storage' | ConnectionModuleError>()
  const [restoreAttempt, retryRestore] = useState(0)
  const [pairing, setPairing] = useState(pair)
  const [initialNotice, setNotice] = useState(notice)
  useEffect(() => {
    let active = true
    void restoreDevice()
      .then((device) => {
        if (active) setDirectory(device ? new Directory(device) : null)
      })
      .catch((error) => {
        if (active) fail(error instanceof ConnectionModuleError ? error : 'storage')
      })
    return () => {
      active = false
    }
  }, [restoreAttempt])
  async function signOut() {
    setDirectory(undefined)
    showRecovery(undefined)
    setPairing(null)
    setNotice(null)
    warn(undefined)
    try {
      const result = directory?.forget()
      await eraseDevice()
      await clearNotifications().catch(() => {})
      if (result && !(await result))
        warn('Local access was removed. Check the account’s devices on another computer to confirm server revocation.')
      setDirectory(null)
      fail(undefined)
    } catch {
      fail('storage')
    }
  }
  async function authenticate(credentials: RemoteDirectoryCall, label: string) {
    warn(undefined)
    const key = await prepareDevice()
    const reply = await requestDirectory(credentials)
    if (reply.kind === 'googleWaiting')
      throw new Error('Finish the Google sign-in in your browser, then enter the code again.')
    if (reply.kind !== 'account') throw new Error('Sign-in did not complete. Please try again.')
    try {
      const { device, save } = await createDevice(key, reply.accountId, label)
      const session = await prove(device, reply.token)
      try {
        await save()
      } catch {
        await requestDirectory({ kind: 'forget', endpointId: device.id }, session.token).catch(() => {})
        throw new Error('Allow this site to save device data before signing in.')
      }
      setDirectory(new Directory(device, session))
    } catch (error) {
      if (!reply.recoveryCode)
        throw error instanceof DirectoryError
          ? error
          : new Error('Could not save this device. Check site data permissions and sign in again.')
      warn('Your account is ready, but this device was not saved. Save the code, then sign in again.')
    }
    if (reply.recoveryCode) showRecovery(reply.recoveryCode)
  }
  if (failure)
    return (
      <Center>
        <ShieldAlert />
        {failure === 'storage' ? (
          <>
            <h2>Device storage unavailable</h2>
            <p>
              Check that this site can use secure browser storage. Removing saved access also clears local drafts and
              requires a new pairing.
            </p>
          </>
        ) : (
          <p role="alert" className="bb-error">
            {failure.message}
          </p>
        )}
        <Button
          variant="outline"
          className="bb-button"
          onClick={() => {
            fail(undefined)
            retryRestore((attempt) => attempt + 1)
          }}
        >
          Try again
        </Button>
        {failure === 'storage' && (
          <Button variant="link" className="bb-link" onClick={() => void signOut()}>
            Remove saved access
          </Button>
        )}
      </Center>
    )
  if (recovery)
    return (
      <Recovery
        code={recovery}
        warning={warning}
        done={() => {
          showRecovery(undefined)
          warn(undefined)
        }}
      />
    )
  if (directory === undefined)
    return (
      <Center>
        <LoaderCircle className="bb-loader" aria-label="Opening Remote" />
      </Center>
    )
  if (!directory)
    return (
      <main className="bb-scroll">
        {warning && (
          <div className="bb-banner" role="status">
            {warning}
          </div>
        )}
        <Auth authenticate={authenticate} pairing={!!pairing} />
      </main>
    )
  return <Remote directory={directory} initialPair={pairing} initialNotice={initialNotice} signOut={signOut} />
}

function start() {
  if ('serviceWorker' in navigator) {
    // The blocked tab does not enter start() until it owns the application.
    const answer = (event: MessageEvent) => {
      if (event.origin !== location.origin || event.data?.kind !== 'remote-active') return
      const reply = event.ports[0]
      reply?.postMessage(true)
      reply?.close()
    }
    navigator.serviceWorker.addEventListener('message', answer)
    window.addEventListener('pagehide', () => navigator.serviceWorker.removeEventListener('message', answer), {
      once: true
    })
    void navigator.serviceWorker.register('/worker.js', { scope: '/', updateViaCache: 'none' }).catch(() => {})
  }
  root.render(
    <ClearBoundary>
      <TooltipProvider>
        <Application />
      </TooltipProvider>
    </ClearBoundary>
  )
}

async function exclusive() {
  if (!navigator.locks) return start()
  await navigator.locks.request('bytebite.remote.active', { ifAvailable: true }, async (lock) => {
    if (!lock) {
      root.render(
        <Center>
          <h2>Remote is open in another tab</h2>
          <p className="bb-muted">
            Use that tab or close it before continuing here. Each browser has a single device identity.
          </p>
          <Button variant="outline" className="bb-button" onClick={() => void exclusive()}>
            Continue here
          </Button>
        </Center>
      )
      return
    }
    start()
    await new Promise<void>((resolve) =>
      window.addEventListener(
        'pagehide',
        () => {
          root.unmount()
          resolve()
        },
        { once: true }
      )
    )
  })
}
window.addEventListener('pageshow', (event) => {
  if (event.persisted) location.reload()
})
void exclusive().catch(() =>
  root.render(
    <Center>
      <h2>Cannot start Remote</h2>
      <p>Check this browser’s site permissions and reopen ByteBite.</p>
    </Center>
  )
)
