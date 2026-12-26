import { Button } from '@/components/ui/button'
import { XIcon } from '@/components/ui/icons'
import { deviceIcon } from '@/components/remote/remote-view'
import { useState } from 'react'
import { useSubmission } from '../account/forms'
import type { DirectoryRequest } from '../connection/directory'
import type { RemoteDirectoryDevice, RemoteDirectorySnapshot, RemotePairRequest, RemoteScope } from '../contracts'
import { compare, Comparison } from './comparison'
import { Permissions } from './permissions'
import './pairing.css'

export function ConnectComputer({
  host,
  snapshot,
  deviceId,
  request,
  onConnected,
  onClose
}: {
  host: RemoteDirectoryDevice
  snapshot: RemoteDirectorySnapshot
  deviceId: string
  request: DirectoryRequest
  onConnected: (hostId: string) => void
  onClose: () => void
}) {
  const granted = snapshot.bindings.find((b) => b.hostId === host.endpointId && b.clientId === deviceId)
  const [scopes, setScopes] = useState<RemoteScope[]>(
    // Changing access starts from what this device already has.
    () => granted?.scopes ?? ['read', 'operate', 'respond']
  )
  const [pending, setPending] = useState<RemotePairRequest>()
  const submit = useSubmission()
  const Icon = deviceIcon(host.kind)
  async function ask() {
    const result = await request({ kind: 'request', hostId: host.endpointId, scopes })
    const pair = result.kind === 'pending' ? await compare(result.request, deviceId, scopes, host.endpointId) : null
    if (!pair) throw new Error('The request came back changed. Deny it on the computer, then try again.')
    setPending(pair)
  }
  return (
    <section className="bbp-panel">
      <header>
        <Icon size={19} />
        <h2>
          {pending ? 'Approve on ' : 'Connect to '}
          <bdi>{host.label}</bdi>
        </h2>
        <Button type="button" variant="ghost" size="icon" aria-label="Close" onClick={onClose}>
          <XIcon size={18} />
        </Button>
      </header>
      {pending ? (
        <Comparison pair={pending} snapshot={snapshot} reset={() => setPending(undefined)} onPaired={onConnected} />
      ) : (
        <form
          onSubmit={(event) => {
            event.preventDefault()
            void submit.run(ask)
          }}
        >
          <div className="bbp-body">
            <p className="bb-muted">You approve this once, on the computer itself. Have it in front of you.</p>
            <fieldset className="bbp-fields" disabled={submit.busy}>
              <Permissions scopes={scopes} setScopes={setScopes} />
            </fieldset>
            {!host.online && (
              <p className="bbp-warning" role="status">
                This computer is offline. Open ByteBite Code there first.
              </p>
            )}
            {submit.error && (
              <p className="bb-error" role="alert">
                {submit.error}
              </p>
            )}
          </div>
          <Button size="lg" disabled={!host.online || submit.busy} type="submit">
            {submit.busy ? 'Asking…' : 'Ask for access'}
          </Button>
        </form>
      )}
    </section>
  )
}
