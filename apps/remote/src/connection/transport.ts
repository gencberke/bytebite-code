import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { Line, Session } from '../bridge/protocol.js'
import type { RemoteDirectoryBinding, RemoteFrame, RemoteOperation, RemoteResponse } from '../contracts'
import type { Device } from './device'
import type { Directory } from './directory'
import type { RemotePeer } from './peer'

const interrupted = 'Connection interrupted. Check the result on the computer before trying again.'
const wrongVersion = 'Update ByteBite Code on both devices to reconnect.'
class OperationError extends Error {}
class ProtocolError extends Error {}
class AccessDenied extends Error {}

function deadline<T>(pending: Promise<T>, ms: number): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(interrupted)), ms)
    pending.then(resolve, reject).finally(() => clearTimeout(timer))
  })
}
// A JS deadline cannot cancel a wasm-bindgen borrow. Close the transport
// immediately, then release a handle only when all raw calls have returned.
class Calls {
  private readonly pending = new Set<Promise<unknown>>()
  track<T>(call: Promise<T>, ms: number) {
    this.pending.add(call)
    const settled = () => this.pending.delete(call)
    void call.then(settled, settled)
    return deadline(call, ms)
  }
  settled = () => Promise.allSettled(this.pending)
}
class Connection {
  private readonly calls = new Calls()
  private closed = false
  constructor(
    private readonly session: Session,
    private readonly release: () => void
  ) {}
  exchange(bytes: Uint8Array, ms: number) {
    return this.calls.track(this.session.exchange(bytes), ms)
  }
  async close() {
    if (this.closed) return
    this.closed = true
    this.session.close()
    this.release()
    await this.calls.settled()
    this.session.free()
  }
}

type Shared = { line: Promise<Line>; calls: Calls; users: number }

/** The browser's one relay connection. It opens with the first computer and closes after the last,
 * so a line nobody answers on is replaced and a working one is never cut by another computer. */
class Endpoint {
  private shared?: Shared
  constructor(private readonly device: Device) {}
  private join() {
    const shared = (this.shared ??= {
      line: this.device.identity.open(location.origin + '/r/' + this.device.accountId + '/'),
      calls: new Calls(),
      users: 0
    })
    shared.users++
    let left = false
    const leave = () => {
      if (left) return
      left = true
      if (--shared.users) return
      if (this.shared === shared) this.shared = undefined
      void shared.line
        .then(async (line) => {
          await Promise.allSettled([line.close(), shared.calls.settled()])
          line.free()
        })
        .catch(() => {})
    }
    return { shared, leave }
  }
  async connect(hostId: string) {
    const { shared, leave } = this.join()
    let abandoned = false
    try {
      const line = await deadline(shared.line, 14000)
      const call = line.connect(hostId)
      void call.then(
        (session) => {
          if (!abandoned) return
          session.close()
          session.free()
        },
        () => {}
      )
      return new Connection(await shared.calls.track(call, 14000), leave)
    } catch (error) {
      abandoned = true
      leave()
      throw error
    }
  }
}
const endpoints = new WeakMap<Device, Endpoint>()
function endpointOf(device: Device) {
  let endpoint = endpoints.get(device)
  if (!endpoint) endpoints.set(device, (endpoint = new Endpoint(device)))
  return endpoint
}

// Directory updates can reorder a grant's scopes without changing its permissions.
function sameScopes(current: RemotePeer['scopes'], incoming: RemotePeer['scopes']) {
  return current.length === incoming.length && current.every((scope) => incoming.includes(scope))
}

const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })

type LivePeer = RemotePeer & {
  status: 'connecting' | 'connected' | 'offline' | 'retrying' | 'incompatible'
  openNotification: (reference: string) => Promise<string>
}

// One instance is pinned to one host and one grant. A previous component or
// delayed callback can never send work to the next selected environment.
class Link {
  private listeners = new Set<() => void>()
  private value: LivePeer
  private session?: Connection
  private denied = false
  private running = false
  private epoch = 0
  private retryAfter = 350
  private timer?: ReturnType<typeof setTimeout>
  private pending = 0
  private version = 2
  private features?: readonly string[]
  constructor(
    private directory: Directory,
    binding: RemoteDirectoryBinding,
    label: string
  ) {
    this.value = {
      hostId: binding.hostId,
      deviceId: directory.device.id,
      accountId: directory.device.accountId,
      grantId: binding.requestId,
      scopes: binding.scopes,
      online: false,
      status: 'offline',
      cursor: '',
      label,
      agent: async (call) => {
        const response = await this.invoke({ kind: 'agent', call })
        if (response.kind !== 'agent') throw new Error(interrupted)
        return response.reply
      },
      io: async (call) => {
        const response = await this.invoke({ kind: 'io', call })
        if (response.kind !== 'io') throw new Error(interrupted)
        return response.reply
      },
      openNotification: async (reference) => {
        const response = await this.invoke({ kind: 'openNotification', reference })
        if (response.kind !== 'notification') throw new Error('This notification is no longer available.')
        return response.sessionId
      }
    }
  }
  getSnapshot = () => this.value
  subscribe = (fn: () => void) => {
    this.listeners.add(fn)
    return () => {
      this.listeners.delete(fn)
    }
  }
  setLabel = (label: string) => {
    if (this.value.label === label) return
    this.value = { ...this.value, label }
    for (const notify of this.listeners) notify()
  }
  private publish(status: LivePeer['status'], cursor = this.value.cursor, change?: RemotePeer['change']) {
    if (this.value.cursor === cursor && this.value.status === status && this.value.features === this.features) return
    this.value = { ...this.value, online: status === 'connected', status, cursor, change, features: this.features }
    for (const notify of this.listeners) notify()
  }
  private allowed() {
    const { accountId, hostId, deviceId, grantId, scopes } = this.value
    const { snapshot } = this.directory.getSnapshot()
    // A changed grant invalidates the old link before React replaces its controls.
    return (
      this.running &&
      !this.denied &&
      this.directory.valid() &&
      snapshot?.accountId === accountId &&
      scopes.includes('read') &&
      snapshot.bindings.some(
        (b) =>
          b.active &&
          b.hostId === hostId &&
          b.clientId === deviceId &&
          b.requestId === grantId &&
          sameScopes(scopes, b.scopes)
      )
    )
  }
  private async exchange(
    session: Connection,
    operation: RemoteOperation,
    version = this.version,
    allowIncompatible = false
  ) {
    const { hostId, grantId, accountId } = this.value
    const frame: RemoteFrame = { version, hostId, grantId, accountId, operation }
    const bytes = encoder.encode(JSON.stringify(frame))
    if (bytes.byteLength > 384 * 1024) throw new OperationError('This request is too large for Remote.')
    const response = await session.exchange(
      bytes,
      operation.kind === 'wait' ? 21000 : operation.kind === 'hello' ? 11000 : 40000
    )
    if (session !== this.session || !this.allowed()) throw new Error(interrupted)
    const result = JSON.parse(decoder.decode(response)) as RemoteResponse
    if (result.kind === 'incompatible') {
      if (allowIncompatible) return result
      throw new ProtocolError(wrongVersion)
    }
    if (result.kind === 'denied') {
      if (operation.kind === 'wait' || operation.kind === 'hello') throw new AccessDenied()
      throw new OperationError('Access denied.')
    }
    if (result.kind === 'error') throw new OperationError(result.message)
    return result
  }
  private async invoke(operation: RemoteOperation) {
    const session = this.session
    if (!this.value.online || !session || !this.allowed()) throw new Error('Wait for this computer to reconnect.')
    if (this.pending >= 12) throw new Error('This connection is busy. Try again.')
    this.pending++
    try {
      return await this.exchange(session, operation)
    } catch (error) {
      if (error instanceof OperationError) throw error
      if (session === this.session) this.failed(error)
      throw new Error(interrupted)
    } finally {
      this.pending--
    }
  }
  private close() {
    this.epoch++
    clearTimeout(this.timer)
    const session = this.session
    this.session = undefined
    this.features = undefined
    if (session) void session.close()
  }
  private failed(error: unknown) {
    if (error instanceof AccessDenied) {
      this.denied = true
      this.directory.retry()
    }
    this.close()
    if (!this.allowed()) return this.publish('offline')
    if (error instanceof ProtocolError) return this.publish('incompatible')
    this.publish('retrying')
    this.timer = setTimeout(this.connect, this.retryAfter * (1 + Math.random() * 0.25))
    this.retryAfter = Math.min(12000, this.retryAfter * 2)
  }
  private connect = async () => {
    if (!this.allowed()) return this.publish('offline')
    const epoch = ++this.epoch
    this.features = undefined
    this.publish('connecting')
    try {
      const { hostId, scopes } = this.value
      const session = await endpointOf(this.directory.device).connect(hostId)
      if (epoch !== this.epoch) {
        void session.close()
        return
      }
      this.session = session
      if (!this.allowed()) throw new Error(interrupted)
      // Ordinary Hello first on v2. Only an explicit Incompatible retries v1.
      let version = 2
      let ready = await this.exchange(session, { kind: 'hello' }, version, true)
      if (ready.kind === 'incompatible') {
        version = 1
        ready = await this.exchange(session, { kind: 'hello' }, version)
      }
      if (
        ready.kind !== 'ready' ||
        ready.version !== version ||
        ready.hostId !== hostId ||
        !Array.isArray(ready.scopes) ||
        !sameScopes(scopes, ready.scopes)
      )
        throw new ProtocolError(wrongVersion)
      this.version = version
      this.features =
        version === 2 && Array.isArray(ready.features)
          ? ready.features.filter((feature): feature is string => typeof feature === 'string')
          : undefined
      let cursor = ready.cursor
      const from = this.value.cursor
      let change: RemotePeer['change']
      if (from && from !== cursor && this.features?.includes('historyUpdates')) {
        const reply = await this.exchange(session, { kind: 'wait', cursor: from })
        if (this.session !== session || !this.allowed()) return
        if (reply.kind !== 'changed') throw new Error(interrupted)
        cursor = reply.cursor
        if (reply.sessionIds) change = { from, sessionIds: reply.sessionIds }
      }
      this.retryAfter = 350
      this.publish('connected', cursor, change)
      while (this.session === session && this.allowed()) {
        const reply = await this.exchange(session, { kind: 'wait', cursor })
        if (reply.kind !== 'changed') throw new Error(interrupted)
        if (cursor !== reply.cursor) {
          const from = cursor
          cursor = reply.cursor
          this.publish('connected', cursor, reply.sessionIds ? { from, sessionIds: reply.sessionIds } : undefined)
        }
      }
      if (epoch === this.epoch) this.reconcile()
    } catch (error) {
      if (epoch === this.epoch) this.failed(error)
    }
  }
  private reconcile = () => {
    if (!this.allowed()) {
      this.close()
      this.publish('offline')
    } else if (this.value.status === 'offline') void this.connect()
  }
  private wake = () => {
    if (document.hidden || !this.running) return
    if (this.value.status === 'retrying') {
      clearTimeout(this.timer)
      void this.connect()
    } else this.reconcile()
  }
  start = () => {
    this.running = true
    const unsubscribe = this.directory.subscribe(this.reconcile)
    document.addEventListener('visibilitychange', this.wake)
    this.reconcile()
    return () => {
      this.running = false
      unsubscribe()
      document.removeEventListener('visibilitychange', this.wake)
      this.close()
      this.publish('offline')
    }
  }
}

export function usePeer(directory: Directory, binding: RemoteDirectoryBinding, label: string) {
  const { hostId, requestId } = binding
  const scopes = [...binding.scopes].sort().join(',')
  // A label is display state. Changing it must never replace the live Link.
  const link = useMemo(() => new Link(directory, binding, label), [directory, hostId, requestId, scopes])
  useEffect(() => {
    link.setLabel(label)
  }, [link, label])
  useEffect(link.start, [link])
  return useSyncExternalStore(link.subscribe, link.getSnapshot)
}
