import { Button } from '@/components/ui/button'
import { ComparisonDigits } from '@/components/remote/comparison-digits'
import { PermissionChoice, permissionSummary } from '@/components/remote/permission-choice'
import { deviceIcon, permissions, type Permission } from '@/components/remote/remote-view'
import { countdown } from '@/components/remote/use-seconds-left'
import { useMobileBack } from '@/components/app-shell/mobile-navigation'
import { useEffect, useRef, useState } from 'react'
import { useSubmission } from '../account/forms'
import type { DirectoryRequest } from '../connection/directory'
import type { RemoteDirectoryDevice, RemoteDirectorySnapshot, RemotePairRequest } from '../contracts'
import { allowed, compare } from './request'

/** Asks for access at once, then shows the number the computer has to show too. */
function accessNote(scopes: Permission[]) {
  if (scopes.includes('terminal')) return 'A terminal can run any command there.'
  if (scopes.some((scope) => scope === 'fileRead' || scope === 'fileWrite')) return 'The terminal is off.'
  return 'Files and terminal are off.'
}

export function ConnectComputer({
  narrow,
  host,
  rights,
  snapshot,
  deviceId,
  request,
  onConnected,
  onClose
}: {
  narrow: boolean
  host: RemoteDirectoryDevice
  rights: Permission[]
  snapshot: RemoteDirectorySnapshot
  deviceId: string
  request: DirectoryRequest
  onConnected: (hostId: string) => void
  onClose: () => void
}) {
  const [scopes, setScopes] = useState(rights)
  const [pending, setPending] = useState<RemotePairRequest>()
  const [choosing, setChoosing] = useState(false)
  const [ended, setEnded] = useState('')
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus(), [])
  const submit = useSubmission()
  const { run } = submit
  const Icon = deviceIcon(host.kind)
  const ask = () => {
    setChoosing(false)
    setPending(undefined)
    setEnded('')
    void run(async () => {
      const result = await request({ kind: 'request', hostId: host.endpointId, scopes })
      const pair = result.kind === 'pending' ? await compare(result.request, deviceId, scopes, host.endpointId) : null
      if (!pair) throw new Error('The request came back changed. Deny it on the computer, then try again.')
      setPending(pair)
    })
  }
  const asked = useRef(false)
  useEffect(() => {
    if (asked.current) return
    asked.current = true
    ask()
  })
  const failed = ended || submit.error
  useMobileBack(narrow && choosing, choosing ? [() => setChoosing(false)] : [], 2)
  return (
    <section className="flex min-h-0 flex-1 flex-col gap-6 px-2">
      <div className="flex flex-1 flex-col items-center gap-3 text-center">
        <span className="surface-inset flex p-3">
          <Icon className="size-6" />
        </span>
        <h2 ref={heading} tabIndex={-1} className="text-title outline-none">
          {choosing ? (
            'Choose access'
          ) : failed ? (
            'Not connected'
          ) : (
            <>
              Approve on <bdi>{host.label}</bdi>
            </>
          )}
        </h2>
        {choosing ? (
          <div className="surface-inset w-full px-4 py-3 text-left">
            <PermissionChoice offered={Object.keys(permissions) as Permission[]} chosen={scopes} onChange={setScopes} />
          </div>
        ) : failed ? (
          <p role="alert" className="text-row text-destructive">
            {failed}
          </p>
        ) : pending ? (
          <Waiting
            key={pending.requestId}
            pair={pending}
            snapshot={snapshot}
            onApproved={() => onConnected(pending.hostId)}
            onEnded={setEnded}
          />
        ) : (
          <p role="status" className="text-row text-muted-foreground">
            Asking for access…
          </p>
        )}
        {!choosing && (
          <div className="surface-inset flex w-full items-center gap-3 px-4 py-3 text-left">
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="text-row">{permissionSummary(scopes)}</span>
              <span className="text-xs text-muted-foreground">{accessNote(scopes)}</span>
            </div>
            <Button size="sm" variant="outline" disabled={submit.busy} onClick={() => setChoosing(true)}>
              Change
            </Button>
          </div>
        )}
      </div>
      <div className="flex shrink-0 flex-col gap-2 pb-2">
        {(choosing || failed) && (
          <Button size="lg" disabled={submit.busy} onClick={ask}>
            {choosing ? 'Ask for access' : 'Try again'}
          </Button>
        )}
        <Button size="lg" variant="outline" onClick={choosing ? () => setChoosing(false) : onClose}>
          {choosing ? 'Back' : 'Cancel'}
        </Button>
      </div>
    </section>
  )
}

/** Follows one request until the computer decides it or it runs out. */
function Waiting({
  pair,
  snapshot,
  onApproved,
  onEnded
}: {
  pair: RemotePairRequest
  snapshot: RemoteDirectorySnapshot
  onApproved: () => void
  /** It was denied, ran out or came back changed. The page offers to ask again. */
  onEnded: (issue: string) => void
}) {
  const [now, tick] = useState(Date.now)
  const [initial] = useState(snapshot)
  const [received, setReceived] = useState(Date.now)
  const [observed, setObserved] = useState(false)
  const [firstUpdate, setFirstUpdate] = useState<RemoteDirectorySnapshot>()
  const host = snapshot.devices.find((d) => d.endpointId === pair.hostId && d.role === 'host')
  const pending = snapshot.pending.find((p) => p.requestId === pair.requestId)
  const binding = snapshot.bindings.find((b) => b.requestId === pair.requestId)
  useEffect(() => {
    const timer = window.setInterval(() => tick(Date.now()), 1000)
    return () => clearInterval(timer)
  }, [])
  useEffect(() => {
    if (pending) setObserved(true)
    if (snapshot !== initial) {
      setFirstUpdate((previous) => previous ?? snapshot)
      setReceived(Date.now())
    }
  }, [snapshot, initial, pending])

  const stale = now >= snapshot.leaseUntilMs || now - received > 15000 || !navigator.onLine
  const seconds = Math.max(0, Math.ceil((pair.expiresAtMs - now) / 1000))
  const mismatch =
    !!(binding && pending) ||
    [pending, binding].some(
      (item) =>
        item && (item.clientId !== pair.clientId || item.hostId !== pair.hostId || !allowed(item.scopes, pair.scopes))
    ) ||
    (pending &&
      (pending.digits !== pair.digits ||
        pending.expiresAtMs !== pair.expiresAtMs ||
        pending.scopes.length !== pair.scopes.length))
  // A sync started before redemption may finish later. Absence is conclusive
  // only after observing this request or two sequential directory snapshots.
  const gone = !stale && !pending && (observed || (firstUpdate && snapshot !== firstUpdate))
  let issue = ''
  if (mismatch) issue = 'The request changed. Deny the request on your computer.'
  else if (host?.suspended) issue = 'This computer was signed out.'
  else if (!binding && !seconds) issue = 'The request expired. Try again when you are at the computer.'
  else if (!binding && gone) issue = 'The request was denied or withdrawn. Check the computer before trying again.'
  const ready = !!binding?.active && !stale && !!host?.online && !issue
  useEffect(() => {
    if (ready) onApproved()
  }, [ready, onApproved])
  useEffect(() => {
    if (issue) onEnded(issue)
  }, [issue, onEnded])
  if (issue) return null
  if (binding)
    return (
      <p role="status" className="text-row">
        {stale ? 'Approved. Waiting for the server to answer.' : 'Approved. Waiting for the computer to come online.'}
      </p>
    )
  return (
    <>
      <p className="text-row text-muted-foreground">
        Check that <bdi>{host?.label ?? 'the computer'}</bdi> shows the same number, then approve there. If it differs,
        deny it.
      </p>
      <ComparisonDigits large digits={pair.digits} className="surface-inset w-full" />
      <p className="text-xs text-muted-foreground tabular-nums">
        <span role="status">
          {stale ? 'Waiting for the server' : host && !host.online ? 'Computer offline' : 'Waiting for approval'}
        </span>{' '}
        · {countdown(seconds)}
      </p>
    </>
  )
}
