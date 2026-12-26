import type {
  RemoteClientAction,
  RemoteClientResult,
  RemoteClientStatus,
  RemoteDirectoryBinding,
  RemoteOperation,
  RemotePairRequest,
  RemoteResponse
} from '../generated/contracts'
import type { RemotePeer } from '../remote-source/peer'
import { clearRemoteStorage, clearRemovedGrants } from '../remote-source/grant-storage.ts'
import { remoteOrigin } from './remote-access.ts'

type Request = (action: RemoteClientAction) => Promise<RemoteClientResult>
type Target = { hostId: string; grantId: string }
export type ClientState = {
  status?: RemoteClientStatus
  peer?: RemotePeer
  dialog?: string
  pending?: RemotePairRequest
  error?: string
  recovery?: string
  busy?: RemoteClientAction['kind']
  google?: 'available' | 'opening' | 'code'
}
class AccessDenied extends Error {}
const interrupted = 'Connection interrupted. Check the result on the computer before trying again.'
function problem(error: unknown) {
  return error instanceof Error ? error.message : typeof error === 'string' ? error : interrupted
}
function bindingFor(status: RemoteClientStatus, target: Target) {
  return status.snapshot?.bindings.find(
    (b) => b.hostId === target.hostId && b.requestId === target.grantId && b.clientId === status.clientId
  )
}

/** The client owns a single selected grant. An old view can never follow the next route.
 * Enrollment and incoming access are separate so selecting a computer cannot share this one. */
export class RemoteClient {
  private state: ClientState = {}
  private listeners = new Set<() => void>()
  private revision = 0
  private stream = 0
  private timer?: ReturnType<typeof setTimeout>
  private googleOrigin?: string
  private googleAttempt = 0
  private checking = false
  private signedOut = false
  private directory?: RemoteClientStatus
  private readonly invoke: Request
  private readonly authorize: (url: string) => Promise<void>
  constructor(invoke: Request, authorize: (url: string) => Promise<void>) {
    this.invoke = invoke
    this.authorize = authorize
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    if (this.listeners.size === 1) {
      globalThis.document?.addEventListener('visibilitychange', this.visibilityChanged)
      if (this.shouldRefresh()) void this.refresh()
    }
    return () => {
      this.listeners.delete(listener)
      if (!this.listeners.size) {
        clearTimeout(this.timer)
        globalThis.document?.removeEventListener('visibilitychange', this.visibilityChanged)
      }
    }
  }
  private publish(patch: Partial<ClientState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }
  open = async (origin: string) => {
    this.publish({ dialog: origin, error: undefined })
    if (this.shouldRefresh()) await this.refresh()
  }
  dismiss = () => {
    if (this.state.recovery || this.state.busy) return
    this.cancelGoogle()
    this.publish({ dialog: undefined, error: undefined })
    if (!this.hasSession()) clearTimeout(this.timer)
  }
  saved = () => this.publish({ recovery: undefined })
  cancelGoogle = () => {
    this.googleAttempt++
    this.googleOrigin = undefined
    if (this.state.google) this.publish({ google: undefined })
  }
  checkGoogle = async (input: string) => {
    this.cancelGoogle()
    const attempt = this.googleAttempt
    try {
      const origin = remoteOrigin(input)
      const reply = await this.invoke({ kind: 'googleStatus', origin })
      if (this.googleAttempt === attempt && reply.kind === 'googleStatus' && reply.enabled) {
        this.googleOrigin = origin
        this.publish({ google: 'available' })
      }
    } catch {
      /* The password flow is independent of Google. */
    }
  }
  beginGoogle = async () => {
    const origin = this.googleOrigin
    if (!origin) return
    const attempt = ++this.googleAttempt
    this.publish({ google: 'opening', error: undefined })
    try {
      const reply = await this.invoke({ kind: 'googleBegin', origin })
      if (this.googleAttempt !== attempt) return
      if (reply.kind !== 'googleAuthorization') throw new Error()
      const address = new URL(reply.url)
      if (
        address.origin !== 'https://accounts.google.com' ||
        address.pathname !== '/o/oauth2/v2/auth' ||
        address.username ||
        address.password
      )
        throw new Error()
      await this.authorize(reply.url)
      if (this.googleAttempt === attempt) this.publish({ google: 'code' })
    } catch {
      if (this.googleAttempt === attempt) this.publish({ google: 'available', error: 'Could not open Google sign-in.' })
    }
  }
  private hasSession() {
    // Even an offline peer needs lease and revocation checks while hidden.
    return Boolean(this.state.peer || this.state.pending)
  }
  private shouldRefresh() {
    return this.hasSession() || !globalThis.document?.hidden
  }
  private visibilityChanged = () => {
    if (this.hasSession()) return
    if (globalThis.document?.hidden) clearTimeout(this.timer)
    else if (this.state.dialog !== undefined || !this.state.status) void this.refresh()
  }
  private schedule() {
    clearTimeout(this.timer)
    if (
      !this.signedOut &&
      this.listeners.size &&
      (this.hasSession() || (this.state.dialog !== undefined && !globalThis.document?.hidden))
    )
      this.timer = setTimeout(() => void this.refresh(), this.state.pending ? 1400 : 4000)
  }
  private releaseGrant(peer: RemotePeer, patch: Partial<ClientState> = {}) {
    this.stream++
    this.publish({
      ...patch,
      peer: undefined,
      pending: undefined,
      error: 'Access to this computer has ended. Pair it again to reconnect.',
      dialog: patch.status?.origin ?? this.state.status?.origin ?? ''
    })
    if (!patch.status?.available || !bindingFor(patch.status, peer)) clearRemoteStorage(peer)
  }
  private reconcileStorage(status: RemoteClientStatus) {
    if (!status.available || !status.snapshot || !status.clientId) return
    const previous = this.directory
    this.directory = status
    if (previous?.clientId === status.clientId) {
      clearRemovedGrants(previous.snapshot, status.clientId, status.snapshot)
    }
  }
  refresh = async () => {
    if (this.signedOut || this.checking || this.state.busy) return
    this.checking = true
    const revision = this.revision
    try {
      const result = await this.invoke({ kind: 'status' })
      if (revision !== this.revision || result.kind !== 'status') return
      const { status } = result
      const { peer, pending } = this.state
      const patch: Partial<ClientState> = { status }
      if (pending && status.available) {
        const pair = status.snapshot?.bindings.find(
          (b) => b.requestId === pending.requestId && b.clientId === status.clientId && b.hostId === pending.hostId
        )
        if (!pair && !status.snapshot?.pending.some((p) => p.requestId === pending.requestId)) {
          patch.error = 'Pairing was declined or expired. Request a new code on the other computer.'
          patch.pending = undefined
        }
      }
      if (peer) {
        const grant = bindingFor(status, peer)
        // A network outage preserves the pinned target. A definitive
        // denial or removal drops it in Rust, even without a directory snapshot.
        if (
          !status.hostId ||
          !status.grantId ||
          status.hostId !== peer.hostId ||
          status.grantId !== peer.grantId ||
          (status.available && !grant)
        ) {
          this.releaseGrant(peer, patch)
          this.reconcileStorage(status)
          return
        } else if (!status.connected || (status.available && !grant?.active)) {
          if (peer.online) {
            this.stream++
            patch.peer = { ...peer, online: false, change: undefined }
          }
        } else if (!peer.online) {
          const next = { ...peer, online: true, change: undefined }
          patch.peer = next
          this.publish(patch)
          this.reconcileStorage(status)
          void this.watch(next)
          return
        }
      }
      this.publish(patch)
      this.reconcileStorage(status)
    } catch (error) {
      if (revision === this.revision) {
        const peer = this.state.peer
        if (peer?.online) this.stream++
        this.publish({
          status: undefined,
          peer: peer ? { ...peer, online: false, change: undefined } : undefined,
          error: problem(error)
        })
      }
    } finally {
      this.checking = false
      if (this.revision !== revision && !this.state.busy) void this.refresh()
      else this.schedule()
    }
  }
  private async exchange(target: Target, operation: RemoteOperation): Promise<RemoteResponse> {
    const stream = this.stream
    const current = () =>
      stream === this.stream &&
      this.state.peer?.hostId === target.hostId &&
      this.state.peer.grantId === target.grantId &&
      this.state.peer.online
    if (!current()) throw new Error(interrupted)
    const result = await this.invoke({ kind: 'exchange', ...target, operation })
    if (!current() || result.kind !== 'response') throw new Error(interrupted)
    const response = result.response
    if (response.kind === 'error') throw new Error(response.message)
    if (response.kind === 'denied') {
      if (operation.kind === 'wait') throw new AccessDenied()
      throw new Error('Access to this action has ended.')
    }
    return response
  }
  private async watch(peer: RemotePeer) {
    const stream = this.stream
    const { hostId, grantId } = peer
    let cursor = peer.cursor
    try {
      while (stream === this.stream) {
        const response = await this.exchange({ hostId, grantId }, { kind: 'wait', cursor })
        if (stream !== this.stream) return
        if (response.kind !== 'changed') throw new Error(interrupted)
        if (cursor !== response.cursor) {
          const from = cursor
          cursor = response.cursor
          this.publish({
            peer: {
              ...peer,
              cursor,
              change: response.sessionIds ? { from, sessionIds: response.sessionIds } : undefined
            }
          })
        }
      }
    } catch (error) {
      if (stream !== this.stream) return
      if (error instanceof AccessDenied) this.releaseGrant(peer)
      else {
        this.stream++
        this.publish({ peer: { ...peer, cursor, online: false, change: undefined } })
      }
      this.schedule()
    }
  }
  private activate(status: RemoteClientStatus, grant: RemoteDirectoryBinding, response: RemoteResponse) {
    const host = status.snapshot?.devices.find(
      (d) => d.role === 'host' && d.endpointId === grant.hostId && !d.suspended
    )
    if (
      !host ||
      !status.clientId ||
      !status.snapshot ||
      response.kind !== 'ready' ||
      response.version !== 1 ||
      response.hostId !== host.endpointId ||
      !response.scopes.includes('read') ||
      response.scopes.length !== grant.scopes.length ||
      response.scopes.some((s) => !grant.scopes.includes(s))
    )
      throw new Error(interrupted)
    const target = { hostId: host.endpointId, grantId: grant.requestId }
    const peer: RemotePeer = {
      ...target,
      accountId: status.snapshot.accountId,
      deviceId: status.clientId,
      label: host.label,
      scopes: response.scopes,
      online: true,
      cursor: response.cursor,
      agent: async (call) => {
        const result = await this.exchange(target, { kind: 'agent', call })
        if (result.kind !== 'agent') throw new Error(interrupted)
        return result.reply
      },
      io: async (call) => {
        const result = await this.exchange(target, { kind: 'io', call })
        if (result.kind !== 'io') throw new Error(interrupted)
        return result.reply
      }
    }
    this.stream++
    this.publish({ peer, dialog: undefined, pending: undefined })
    void this.watch(peer)
  }
  run = async (
    action: Exclude<RemoteClientAction, { kind: 'exchange' | 'googleBegin' | 'googleStatus' | 'status' }>
  ) => {
    if (this.state.busy || this.state.recovery) return
    const revision = ++this.revision
    // Local access ends immediately even if the directory cannot confirm removal.
    if (action.kind === 'signOut') {
      this.signedOut = true
      this.directory = undefined
      clearTimeout(this.timer)
      this.stream++
      this.cancelGoogle()
      this.publish({ peer: undefined, pending: undefined, status: undefined })
      clearRemoteStorage()
    }
    this.publish({ busy: action.kind, error: undefined })
    try {
      if (action.kind === 'enable' || action.kind === 'googleEnable')
        action = { ...action, origin: remoteOrigin(action.origin) }
      const current = this.state.status
      const grant = action.kind === 'connect' && current ? bindingFor(current, action) : undefined
      if (action.kind === 'connect' && (!current?.available || !grant?.active))
        throw new Error('This computer is offline. Try again when it is online.')
      const reply = await this.invoke(action)
      if (revision !== this.revision) return
      if (reply.kind === 'registrationIncomplete') this.publish({ recovery: reply.recoveryCode, error: reply.message })
      else if (reply.kind === 'enabled') {
        this.signedOut = false
        this.cancelGoogle()
        this.publish({ recovery: reply.recoveryCode ?? undefined })
      } else if (reply.kind === 'pending') this.publish({ pending: reply.request })
      else if (reply.kind === 'response' && grant && current) this.activate(current, grant, reply.response)
      else if (reply.kind === 'ok' && (action.kind === 'signOut' || action.kind === 'leave')) {
        this.stream++
        this.publish({
          peer: undefined,
          dialog: undefined,
          pending: undefined,
          ...(action.kind === 'signOut' ? { status: undefined } : {})
        })
      } else throw new Error(interrupted)
    } catch (error) {
      if (revision === this.revision)
        this.publish({ error: problem(error), dialog: this.state.dialog ?? this.state.status?.origin ?? '' })
    } finally {
      if (revision === this.revision) {
        this.publish({ busy: undefined })
        void this.refresh()
      }
    }
  }
}
