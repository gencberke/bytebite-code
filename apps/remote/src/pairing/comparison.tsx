import { Button } from '@/components/ui/button'
import { useEffect, useState } from 'react'
import type { RemoteDirectorySnapshot, RemotePairRequest, RemoteScope } from '../contracts'
import { ScopeList } from './permissions'

const endpoint = /^[a-f0-9]{64}$/

function allowed(actual: RemoteScope[], requested: RemoteScope[]) {
  return actual.includes('read') && actual.every((s) => requested.includes(s)) && new Set(actual).size === actual.length
}

// Match the independently computed code shown on the native host.
export async function compare(pair: RemotePairRequest, deviceId: string, requested: RemoteScope[], hostId?: string) {
  if (
    (hostId && pair.hostId !== hostId) ||
    pair.clientId !== deviceId ||
    !endpoint.test(deviceId) ||
    !endpoint.test(pair.hostId) ||
    !endpoint.test(pair.requestId) ||
    !Number.isSafeInteger(pair.expiresAtMs) ||
    !allowed(pair.scopes, requested) ||
    requested.length !== pair.scopes.length
  )
    return null
  const data = new TextEncoder().encode(['ByteBite pair v1', pair.hostId, deviceId, pair.requestId].join('\n'))
  const digest = await crypto.subtle.digest('SHA-256', data)
  const digits = String(new DataView(digest).getUint32(0, false) % 100000000).padStart(8, '0')
  return digits === pair.digits ? { ...pair, digits } : null
}

export function Comparison({
  pair,
  snapshot,
  reset,
  onPaired
}: {
  pair: RemotePairRequest
  snapshot: RemoteDirectorySnapshot
  reset: () => void
  onPaired: (hostId: string) => void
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
  if (mismatch) issue = 'Pairing details changed. Deny the request on your computer.'
  else if (host?.suspended) issue = 'This computer is suspended.'
  else if (!binding && !seconds) issue = 'The pairing request expired. Generate a new code on your computer.'
  else if (!binding && gone) issue = 'The request was denied or withdrawn. Check the computer before trying again.'
  const ready = !!binding?.active && !stale && host?.online && !issue
  return (
    <div className="bbp-comparison">
      <strong>
        <bdi>{host?.label || 'Computer'}</bdi>
      </strong>
      <code className="bbp-key">{pair.hostId}</code>
      {issue ? (
        <>
          <p role="alert" className="bb-error">
            {issue}
          </p>
          <Button variant="outline" onClick={reset}>
            Use a new code
          </Button>
        </>
      ) : binding ? (
        <>
          <h3>Pairing approved</h3>
          <ScopeList scopes={binding.scopes} />
          {!ready && (
            <p role="status" className="bbp-warning">
              {stale ? 'Waiting for the directory to reconnect.' : 'Paired. Waiting for the computer to come online.'}
            </p>
          )}
          <Button size="lg" disabled={!ready} onClick={() => onPaired(pair.hostId)}>
            Open computer
          </Button>
        </>
      ) : (
        <>
          <p>
            Compare these eight digits with the request on your computer. Approve there only if the digits and device
            match.
          </p>
          <output aria-label="Comparison digits" className="bbp-digits">
            {pair.digits}
          </output>
          <p role="status">
            {stale
              ? 'Waiting for the directory to reconnect'
              : host && !host.online
                ? 'Computer offline'
                : 'Waiting for approval'}{' '}
            · {seconds}s left
          </p>
          <strong>Requested access</strong>
          <ScopeList scopes={pair.scopes} />
          <p className="bbp-warning">
            If anything differs, deny the request on your computer. Closing this window leaves the request pending.
          </p>
        </>
      )}
    </div>
  )
}
