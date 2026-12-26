import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { XIcon } from '@/components/ui/icons'
import { Monitor } from 'lucide-react'
import { useCallback, useId, useLayoutEffect, useRef, useState, type FormEvent } from 'react'
import type { DirectoryRequest } from '../connection/directory'
import type { RemoteDirectorySnapshot, RemotePairRequest, RemoteScope } from '../contracts'
import { compare, Comparison } from './comparison'
import { manualCode, parsePairLink, type PairLink } from './pair-link'
import { Permissions } from './permissions'
import { Scan, ScanButtons } from './scan'
import './pairing.css'

type Props = {
  initial: PairLink | null
  snapshot: RemoteDirectorySnapshot
  deviceId: string
  request: DirectoryRequest
  onPaired: (hostId: string) => void
  onClose: () => void
}

export function PairComputer({ initial, snapshot, deviceId, request, onPaired, onClose }: Props) {
  const input = useId()
  const [link, setLink] = useState(initial)
  const [text, setText] = useState('')
  const [scanning, scan] = useState<{ file?: File }>()
  const [scopes, setScopes] = useState<RemoteScope[]>(['read', 'operate', 'respond'])
  const [busy, setBusy] = useState(false)
  const inFlight = useRef(false)
  const [error, setError] = useState('')
  const [pending, setPending] = useState<RemotePairRequest>()
  const failure = useRef<HTMLParagraphElement>(null)
  useLayoutEffect(() => {
    if (error) failure.current?.scrollIntoView({ block: 'nearest' })
  }, [error])
  const host = link && snapshot.devices.find((d) => d.endpointId === link.hostId && d.role === 'host')
  const code = manualCode(link?.code ?? text)
  const invalid =
    !link && !!text && !code && (text.replace(/[ -]/g, '').length >= 12 || /[^0-9a-hjkmnp-tv-z -]/i.test(text))
  const blocked = link && (!host || !host.online || host.suspended)
  const accept = useCallback((value: PairLink) => {
    scan(undefined)
    setText('')
    setLink(value)
    setError('')
  }, [])
  const cancel = useCallback((reason?: string) => {
    scan(undefined)
    setError(reason ?? '')
  }, [])
  function reset() {
    setPending(undefined)
    setLink(null)
    setText('')
    setError('')
    setScopes(['read', 'operate', 'respond'])
  }

  async function redeem(event: FormEvent) {
    event.preventDefault()
    if (!code || blocked || inFlight.current || pending || scanning) return
    inFlight.current = true
    setBusy(true)
    setError('')
    try {
      const result = await request({ kind: 'redeem', code, scopes })
      const pair = result.kind === 'pending' ? await compare(result.request, deviceId, scopes, link?.hostId) : null
      if (!pair) {
        setError(
          'Device, permissions or comparison digits do not match. Deny the request on the computer and get a new code.'
        )
        return
      }
      setPending(pair)
    } catch (e) {
      const reason = e instanceof Error ? e.message : 'Could not confirm the request.'
      setError(reason + ' Check the computer for a pending request before using a fresh code from the same account.')
    } finally {
      setText('')
      setLink(null)
      inFlight.current = false
      setBusy(false)
    }
  }

  return (
    <section className="bbp-panel">
      <header>
        <Monitor size={19} aria-hidden />
        <h2>{pending ? 'Confirm pairing' : 'Pair a computer'}</h2>
        <Button type="button" variant="ghost" size="icon" aria-label="Close pairing" onClick={onClose}>
          <XIcon size={18} />
        </Button>
      </header>
      {pending ? (
        <Comparison pair={pending} snapshot={snapshot} reset={reset} onPaired={onPaired} />
      ) : scanning ? (
        <Scan file={scanning.file} accept={accept} cancel={cancel} />
      ) : (
        <form onSubmit={redeem} autoComplete="off">
          <div className="bbp-body">
            <p className="bb-muted">
              On your computer, open Remote access and create a code under Pair a device. Use the same account on both
              devices.
            </p>
            <fieldset className="bbp-fields" disabled={busy}>
              {link ? (
                <div className="bbp-target">
                  <strong>
                    <bdi>{host?.label || 'Scanned computer'}</bdi>
                  </strong>
                  <code className="bbp-key">{link.hostId}</code>
                  {blocked && (
                    <p className="bbp-warning" role="status">
                      {!host
                        ? 'This computer is not listed on this account. Check the account or wait for sync.'
                        : host.suspended
                          ? 'This computer is suspended.'
                          : 'This computer is offline. Reconnect it before pairing.'}
                    </p>
                  )}
                  <Button type="button" variant="link" className="px-0" onClick={reset}>
                    Use another code
                  </Button>
                </div>
              ) : (
                <>
                  <ScanButtons
                    scan={(file) => {
                      setError('')
                      scan({ file })
                    }}
                  />
                  <label htmlFor={input}>One-time pairing code</label>
                  <Input
                    className="font-mono uppercase"
                    id={input}
                    aria-invalid={invalid}
                    autoCapitalize="characters"
                    inputMode="text"
                    spellCheck={false}
                    autoCorrect="off"
                    placeholder="XXXX XXXX XXXX"
                    value={text}
                    maxLength={32}
                    onPaste={(e) => {
                      const pasted = parsePairLink(e.clipboardData.getData('text/plain'))
                      if (pasted) {
                        e.preventDefault()
                        accept(pasted)
                      }
                    }}
                    onChange={(e) => {
                      setText(e.target.value)
                      setError('')
                    }}
                  />
                  {invalid ? (
                    <small className="bb-error" role="alert">
                      Use the 12 characters on your computer. The letters I, L, O and U are never used.
                    </small>
                  ) : (
                    <small className="bb-muted">12 characters · Valid for two minutes</small>
                  )}
                </>
              )}
              {error && (
                <p ref={failure} className="bb-error" role="alert">
                  {error}
                </p>
              )}
              <Permissions scopes={scopes} setScopes={setScopes} />
            </fieldset>
          </div>
          <Button size="lg" disabled={!code || !!blocked || busy} type="submit">
            {busy ? 'Requesting approval…' : 'Request pairing'}
          </Button>
        </form>
      )}
    </section>
  )
}
