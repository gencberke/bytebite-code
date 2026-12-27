import type {
  RemoteClientAction,
  RemoteClientConnection,
  RemoteClientResult,
  RemoteClientStatus,
  RemoteOperation,
  RemotePairRequest,
  RemoteResponse,
  RemoteScope
} from '../generated/contracts'
import type { RemotePeer } from '../remote-source/peer'
import { clearRemoteStorage, clearRemovedGrants } from '../remote-source/grant-storage.ts'
import { remoteOrigin } from './remote-access.ts'

const serverKey = 'bytebite.remoteClientOrigin'
type Request = (action: RemoteClientAction) => Promise<RemoteClientResult>
type Target = { hostId: string; grantId: string }
export type ClientState = {
  status?: RemoteClientStatus
  /** Every computer that answered since it granted access, reachable now or not. */
  peers: readonly RemotePeer[]
  /** The one on screen. Absent while this computer is. */
  peer?: RemotePeer
  /** The devices dialog, open over any Session. */
  dialog?: boolean
  /** What a first sign-in still has to ask. */
  setup?: 'name' | 'add'
  pending?: RemotePairRequest
  error?: string
  /** The computer whose request was declined or ran out. */
  declined?: string
  /** The last list the directory confirmed, shown as unknown while it is out of reach. */
  known?: RemoteClientStatus['snapshot']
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
function sameList<T>(left?: readonly T[], right?: readonly T[]) {
  return (
    left === right ||
    (!!left && !!right && left.length === right.length && left.every((value, index) => value === right[index]))
  )
}

/** Follows every computer that granted access and which of them is on screen. A peer is pinned to one
 * grant, so an old view can never follow another computer. Enrollment and incoming access are separate so selecting a computer cannot share this one. */
export class RemoteClient {
  private state: ClientState = { peers: [] }
  private listeners = new Set<() => void>()
  private revision = 0
  private streams = new Map<string, number>()
  private chosen?: string
  /** Shown as soon as it answers. */
  private wanted?: string
  private timer?: ReturnType<typeof setTimeout>
  private googleOrigin?: string
  private googleAttempt = 0
  private checking?: Promise<void>
  private viewers = 0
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
  private publish(patch: Partial<Omit<ClientState, 'peer'>>) {
    const next = { ...this.state, ...patch }
    this.state = { ...next, peer: next.peers.find((peer) => peer.grantId === this.chosen) }
    for (const listener of this.listeners) listener()
  }
  /** The server of the last sign-in, or the one this build was made for. */
  server = () => {
    const preset = import.meta.env?.VITE_BYTEBITE_GATEWAY ?? ''
    try {
      return this.state.status?.origin ?? localStorage.getItem(serverKey) ?? preset
    } catch {
      return preset
    }
  }
  /** Keeps the device list current while a view shows it. */
  watchDevices = () => {
    this.viewers++
    if (this.shouldRefresh()) void this.refresh()
    return () => {
      this.viewers--
      this.schedule()
    }
  }
  retry = async () => {
    this.publish({ error: undefined })
    await this.refresh()
  }
  open = async () => {
    this.publish({ dialog: true, error: undefined })
    if (this.shouldRefresh()) await this.refresh()
  }
  dismiss = () => {
    if (this.state.recovery || this.state.busy) return
    this.cancelGoogle()
    this.publish({ dialog: false, error: undefined })
    if (!this.hasSession()) clearTimeout(this.timer)
  }
  saved = () => this.publish({ recovery: undefined })
  advance = (setup?: 'add') => this.publish({ setup })
  /** Stops waiting. Only the other computer can decide a request it already received. */
  cancelRequest = () => this.publish({ pending: undefined })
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
    return Boolean(this.state.peers.length || this.state.pending || this.state.status?.connections.length)
  }
  private listed() {
    return this.state.dialog || this.viewers > 0
  }
  private shouldRefresh() {
    return this.hasSession() || !globalThis.document?.hidden
  }
  private visibilityChanged = () => {
    if (this.hasSession()) return
    if (globalThis.document?.hidden) clearTimeout(this.timer)
    else if (this.listed() || !this.state.status) void this.refresh()
  }
  private schedule() {
    clearTimeout(this.timer)
    if (
      !this.signedOut &&
      this.listeners.size &&
      (this.hasSession() || (this.listed() && !globalThis.document?.hidden))
    )
      this.timer = setTimeout(() => void this.refresh(), this.state.pending ? 1400 : 4000)
  }
  /** Shows a computer, or this one. */
  choose = (grantId?: string) => {
    this.wanted = undefined
    this.chosen = grantId
    this.publish({ dialog: false, error: undefined })
  }
  /** Shows a computer at once when it is connected, else asks it to answer first. */
  show = (hostId: string, grantId: string) => {
    if (this.state.peers.some((peer) => peer.grantId === grantId && peer.online)) return this.choose(grantId)
    this.wanted = grantId
    return this.run({ kind: 'connect', hostId, grantId })
  }
  private advanceStream(grantId: string) {
    const stream = (this.streams.get(grantId) ?? 0) + 1
    this.streams.set(grantId, stream)
    return stream
  }
  private replace(peer: RemotePeer) {
    this.publish({ peers: this.state.peers.map((item) => (item.grantId === peer.grantId ? peer : item)) })
  }
  /** Without a status the computer itself refused, which no directory can overrule. */
  private releaseGrant(peer: RemotePeer, status?: RemoteClientStatus) {
    this.advanceStream(peer.grantId)
    const shown = this.chosen === peer.grantId
    if (shown) this.chosen = undefined
    this.publish({
      peers: this.state.peers.filter((item) => item.grantId !== peer.grantId),
      ...(shown && { error: 'Access to this computer has ended. Connect again to continue.', dialog: true })
    })
    if (!status?.available || !bindingFor(status, peer)) clearRemoteStorage(peer)
  }
  /** Brings the peers in line with the connections the engine holds. */
  private follow(status: RemoteClientStatus) {
    for (const peer of this.state.peers) {
      const connection = status.connections.find((c) => c.hostId === peer.hostId && c.grantId === peer.grantId)
      // A network outage keeps the connection listed. A definitive denial or
      // removal drops it in Rust, even without a directory snapshot.
      if (connection?.ended) this.releaseGrant(peer)
      else if (!connection || (status.available && !bindingFor(status, peer))) this.releaseGrant(peer, status)
    }
    for (const connection of status.connections) {
      const grant = bindingFor(status, connection)
      const peer = this.state.peers.find((item) => item.grantId === connection.grantId)
      const connected = connection.connected && !connection.ended && (!status.available || !!grant?.active)
      if (!peer) {
        const next = connected && grant && this.peer(status, connection, grant.scopes)
        if (next) {
          this.publish({ peers: [...this.state.peers, next] })
          void this.watch(next)
        }
        continue
      }
      const label = this.hostOf(status, peer.hostId)?.label ?? peer.label
      const nextScopes = grant?.scopes ?? peer.scopes
      const nextFeatures = connection.features
      if (
        connected === peer.online &&
        label === peer.label &&
        sameList(nextScopes, peer.scopes) &&
        sameList(nextFeatures, peer.features)
      )
        continue
      const next: RemotePeer = {
        ...peer,
        label,
        scopes: nextScopes,
        features: nextFeatures,
        online: connected,
        // Watch resumes from peer.cursor. The fresh Hello tells us whether
        // its first Wait will return the missing rows immediately.
        awaitingChanges:
          connected && (peer.online ? peer.awaitingChanges : !!peer.cursor && peer.cursor !== connection.cursor),
        change: connected === peer.online ? peer.change : undefined
      }
      if (connected === peer.online) this.replace(next)
      else {
        this.advanceStream(peer.grantId)
        this.replace(next)
        if (connected) void this.watch(next)
      }
    }
    const { wanted } = this
    if (wanted && this.state.peers.some((peer) => peer.grantId === wanted && peer.online)) this.choose(wanted)
  }
  private hostOf(status: RemoteClientStatus, hostId: string) {
    return status.snapshot?.devices.find((d) => d.role === 'host' && d.endpointId === hostId && !d.suspended)
  }
  private reconcileStorage(status: RemoteClientStatus) {
    if (!status.available || !status.snapshot || !status.clientId) return
    const previous = this.directory
    this.directory = status
    if (previous?.clientId === status.clientId) {
      clearRemovedGrants(previous.snapshot, status.clientId, status.snapshot)
    }
  }
  /** Joins a read already under way, so a caller can rely on the result. */
  refresh = (): Promise<void> => {
    // A computer that is slow to answer must not hold back the lease of the others.
    if (this.signedOut || (this.state.busy && this.state.busy !== 'connect')) return Promise.resolve()
    return (this.checking ??= this.check())
  }
  private async check() {
    const revision = this.revision
    try {
      const result = await this.invoke({ kind: 'status' })
      if (revision !== this.revision || result.kind !== 'status') return
      const { status } = result
      const { pending } = this.state
      const patch: Partial<ClientState> = {
        status,
        known: status.snapshot ?? (status.clientId ? this.state.known : undefined)
      }
      if (pending && status.available) {
        const pair = status.snapshot?.bindings.find(
          (b) => b.requestId === pending.requestId && b.clientId === status.clientId && b.hostId === pending.hostId
        )
        if (pair) patch.pending = undefined
        else if (!status.snapshot?.pending.some((p) => p.requestId === pending.requestId)) {
          patch.declined = pending.hostId
          patch.pending = undefined
        }
      }
      this.publish(patch)
      this.follow(status)
      this.reconcileStorage(status)
    } catch (error) {
      if (revision === this.revision) {
        for (const { grantId } of this.state.peers) this.advanceStream(grantId)
        this.publish({
          status: undefined,
          peers: this.state.peers.map((peer) => ({ ...peer, online: false, change: undefined })),
          error: problem(error)
        })
      }
    } finally {
      this.checking = undefined
      if (this.revision !== revision && !this.state.busy) void this.refresh()
      else this.schedule()
    }
  }
  private async exchange(target: Target, operation: RemoteOperation): Promise<RemoteResponse> {
    const stream = this.streams.get(target.grantId)
    const current = () =>
      stream === this.streams.get(target.grantId) &&
      this.state.peers.some((p) => p.hostId === target.hostId && p.grantId === target.grantId && p.online)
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
    const { hostId, grantId } = peer
    const stream = this.advanceStream(grantId)
    const latest = () =>
      stream === this.streams.get(grantId) ? this.state.peers.find((item) => item.grantId === grantId) : undefined
    let cursor = peer.cursor
    try {
      while (latest()) {
        const response = await this.exchange({ hostId, grantId }, { kind: 'wait', cursor })
        const current = latest()
        if (!current) return
        if (response.kind !== 'changed') throw new Error(interrupted)
        if (cursor !== response.cursor || current.awaitingChanges) {
          const from = cursor
          cursor = response.cursor
          this.replace({
            ...current,
            cursor,
            awaitingChanges: false,
            change: response.sessionIds ? { from, sessionIds: response.sessionIds } : undefined
          })
        }
      }
    } catch (error) {
      const current = latest()
      if (!current) return
      if (error instanceof AccessDenied) this.releaseGrant(current)
      else {
        this.advanceStream(grantId)
        this.replace({ ...current, online: false, change: undefined })
      }
      this.schedule()
    }
  }
  private peer(
    status: RemoteClientStatus,
    connection: RemoteClientConnection,
    scopes: readonly RemoteScope[]
  ): RemotePeer | undefined {
    const host = this.hostOf(status, connection.hostId)
    if (!host || !status.clientId || !status.snapshot || !scopes.includes('read')) return undefined
    const target = { hostId: connection.hostId, grantId: connection.grantId }
    return {
      ...target,
      accountId: status.snapshot.accountId,
      deviceId: status.clientId,
      label: host.label,
      scopes,
      features: connection.features,
      online: true,
      cursor: connection.cursor,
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
  }
  run = async (
    action: Exclude<RemoteClientAction, { kind: 'exchange' | 'googleBegin' | 'googleStatus' | 'status' }>
  ): Promise<void> => {
    if (this.state.busy || this.state.recovery) return
    // A computer that only accepts connections shares its sign-in the first
    // time it reaches for the account.
    if (
      (action.kind === 'request' || action.kind === 'rename' || action.kind === 'forget') &&
      !this.state.status?.clientId
    ) {
      await this.run({ kind: 'join' })
      await this.refresh()
      if (!this.state.status?.clientId) return
    }
    const revision = ++this.revision
    // Local access ends immediately even if the directory cannot confirm removal.
    if (action.kind === 'signOut') {
      this.signedOut = true
      this.directory = undefined
      clearTimeout(this.timer)
      this.streams.clear()
      this.chosen = this.wanted = undefined
      this.cancelGoogle()
      this.publish({ peers: [], pending: undefined, status: undefined, known: undefined, setup: undefined })
      clearRemoteStorage()
    }
    this.publish({ busy: action.kind, error: undefined, declined: undefined })
    try {
      if (action.kind === 'enable' || action.kind === 'googleEnable')
        action = { ...action, origin: remoteOrigin(action.origin) }
      const current = this.state.status
      const grant = action.kind === 'connect' && current ? bindingFor(current, action) : undefined
      if (action.kind === 'connect' && (!current?.available || !grant?.active))
        throw new Error('This computer is offline. Try again when it is online.')
      const reply = await this.invoke(action)
      if (revision !== this.revision) return
      if (reply.kind === 'registrationIncomplete') {
        this.publish({ recovery: reply.recoveryCode, error: reply.message })
        if (action.kind === 'enable') this.remember(action.origin)
      } else if (reply.kind === 'enabled') {
        this.cancelGoogle()
        this.publish({ recovery: reply.recoveryCode ?? undefined, setup: 'name' })
        if (action.kind === 'enable' || action.kind === 'googleEnable') this.remember(action.origin)
      } else if (reply.kind === 'pending') this.publish({ pending: reply.request })
      else if (reply.kind === 'ok' && action.kind === 'signOut') {
        this.publish({ peers: [], pending: undefined, status: undefined })
      } else if (reply.kind !== 'ok') throw new Error(interrupted)
    } catch (error) {
      if (action.kind === 'connect') this.wanted = undefined
      if (revision === this.revision)
        this.publish({ error: problem(error), dialog: this.state.dialog || !this.viewers })
    } finally {
      if (revision === this.revision) {
        // Settled either way: the next read says whether a sign-in is left.
        this.signedOut = false
        this.publish({ busy: undefined })
        void this.refresh()
      }
    }
  }
  private remember(origin: string) {
    try {
      localStorage.setItem(serverKey, origin)
    } catch {
      // Sign-in works without a remembered address.
    }
  }
}
