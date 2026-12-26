import { useEffect, useMemo, useSyncExternalStore } from 'react'
import type { Session } from '../bridge/protocol.js'
import type { RemoteDirectoryBinding, RemoteFrame, RemoteOperation, RemoteResponse } from '../contracts'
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
// immediately, then release the handle only when all raw calls have returned.
class Connection {
  private readonly calls = new Set<Promise<unknown>>()
  private closed = false
  constructor(private readonly session: Session) {}
  private track<T>(call: Promise<T>, ms: number) {
    this.calls.add(call)
    const settled = () => this.calls.delete(call)
    void call.then(settled, settled)
    return deadline(call, ms)
  }
  connect(hostId: string) {
    return this.track(this.session.connect(hostId), 14000)
  }
  exchange(bytes: Uint8Array, ms: number) {
    return this.track(this.session.exchange(bytes), ms)
  }
  async close() {
    if (this.closed) return
    this.closed = true
    await Promise.allSettled([this.session.close(), ...this.calls])
    this.session.free()
  }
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
  private publish(status: LivePeer['status'], cursor = this.value.cursor, change?: RemotePeer['change']) {
    if (this.value.cursor === cursor && this.value.status === status) return
    this.value = { ...this.value, online: status === 'connected', status, cursor, change }
    for (const notify of this.listeners) notify()
  }
  private allowed() {
    const { hostId, deviceId, grantId } = this.value
    return (
      this.running &&
      !this.denied &&
      this.directory.valid() &&
      this.directory
        .getSnapshot()
        .snapshot?.bindings.some(
          (b) => b.active && b.hostId === hostId && b.clientId === deviceId && b.requestId === grantId
        )
    )
  }
  private async exchange(session: Connection, operation: RemoteOperation) {
    const { hostId, grantId, accountId } = this.value
    const frame: RemoteFrame = { version: 1, hostId, grantId, accountId, operation }
    const bytes = encoder.encode(JSON.stringify(frame))
    if (bytes.byteLength > 384 * 1024) throw new OperationError('This request is too large for Remote.')
    const response = await session.exchange(
      bytes,
      operation.kind === 'wait' ? 21000 : operation.kind === 'hello' ? 11000 : 40000
    )
    if (session !== this.session || !this.allowed()) throw new Error(interrupted)
    const result = JSON.parse(decoder.decode(response)) as RemoteResponse
    if (result.kind === 'incompatible') throw new ProtocolError(wrongVersion)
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
    this.publish('connecting')
    try {
      const { hostId, accountId, scopes } = this.value
      const session = new Connection(
        await this.directory.device.identity.open(location.origin + '/r/' + accountId + '/')
      )
      if (epoch !== this.epoch) {
        void session.close()
        return
      }
      this.session = session
      await session.connect(hostId)
      if (this.session !== session || !this.allowed()) throw new Error(interrupted)
      const ready = await this.exchange(session, { kind: 'hello' })
      if (
        ready.kind !== 'ready' ||
        ready.version !== 1 ||
        ready.hostId !== hostId ||
        !ready.scopes.includes('read') ||
        ready.scopes.length !== scopes.length ||
        scopes.some((s) => !ready.scopes.includes(s))
      )
        throw new ProtocolError(wrongVersion)
      let cursor = ready.cursor
      this.retryAfter = 350
      this.publish('connected', cursor)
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
  const scopes = binding.scopes.join(',')
  const link = useMemo(() => new Link(directory, binding, label), [directory, hostId, requestId, scopes, label])
  useEffect(link.start, [link])
  return useSyncExternalStore(link.subscribe, link.getSnapshot)
}
