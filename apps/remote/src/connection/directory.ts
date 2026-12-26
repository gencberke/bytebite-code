import type {
  RemoteDirectoryCall as Call,
  RemoteDirectoryReply as Reply,
  RemoteDirectoryError as Failure,
  RemoteDirectorySnapshot as Snapshot
} from '../contracts'
import type { Device } from './device'
import { clearRemovedGrants } from '@/remote-source/grant-storage'

export type DirectoryRequest = (call: Call) => Promise<Reply>
const messages: Record<Failure, string> = {
  invalid: 'Check the details and try again.',
  unauthorized: 'Could not verify your credentials. Check the details and try again.',
  forbidden: 'This device does not have access. Check your account and device status.',
  conflict: 'These details have changed or are already in use. Check and try again.',
  expired: 'This code or request has expired. Start again to get a new one.',
  rateLimited: 'Too many attempts. Wait a minute before trying again.',
  unavailable: 'Cannot reach the ByteBite server. Check your connection and try again.'
}
export class DirectoryError extends Error {
  constructor(readonly code: Failure) {
    super(messages[code])
  }
}

export async function requestDirectory(call: Call, token?: string): Promise<Reply> {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 12500)
  try {
    const response = await fetch('/api/v1', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', ...(token ? { Authorization: 'Bearer ' + token } : {}) },
      body: JSON.stringify(call),
      credentials: 'omit',
      cache: 'no-store',
      redirect: 'error',
      mode: 'same-origin',
      // WebKit can send Origin: null for a same-origin POST under
      // no-referrer. Send only this origin, never a path or pairing data.
      referrerPolicy: 'origin',
      signal: controller.signal
    })
    if (!response.ok) throw new DirectoryError(response.status === 429 ? 'rateLimited' : 'unavailable')
    const result = (await response.json()) as Reply
    if (result.kind === 'error') throw new DirectoryError(result.code)
    return result
  } catch (error) {
    if (error instanceof DirectoryError) throw error
    throw new DirectoryError('unavailable')
  } finally {
    clearTimeout(timer)
  }
}

type Session = Extract<Reply, { kind: 'session' }>
export async function prove(device: Device, enrollment?: string): Promise<Session> {
  const { accountId, identity, id, label } = device
  if (!/^[0-9a-f]{64}$/.test(accountId)) throw new DirectoryError('invalid')
  const result = await requestDirectory(
    { kind: 'challenge', accountId, endpointId: id, role: 'client', purpose: enrollment ? 'enroll' : 'renew' },
    enrollment
  )
  if (result.kind !== 'challenge') throw new DirectoryError('invalid')
  const signature = identity.sign(location.origin, accountId, !!enrollment, result.challenge)
  const session = await requestDirectory({ kind: 'prove', challenge: result.challenge, signature, label }, enrollment)
  if (session.kind !== 'session' || session.snapshot.accountId !== accountId) throw new DirectoryError('invalid')
  return session
}

type State = {
  snapshot: Snapshot | null
  status: 'starting' | 'current' | 'offline' | 'denied'
  message?: string
}

// Poll metadata only. Workspace updates use host-issued invalidations over QUIC.
// One sync at a time prevents a delayed snapshot from re-opening a removed grant.
export class Directory {
  private value: State = { snapshot: null, status: 'starting' }
  private listeners = new Set<() => void>()
  private timer?: ReturnType<typeof setTimeout>
  private timeout?: ReturnType<typeof setTimeout>
  private token?: string
  private renewal = 0
  private lastSeen = 0
  private inflight?: Promise<Snapshot>
  private stopped = false
  constructor(
    readonly device: Device,
    session?: Session
  ) {
    if (session) this.accept(session)
  }
  getSnapshot = () => this.value
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish(next: State) {
    if (this.stopped) return
    this.value = next
    for (const listener of this.listeners) listener()
  }
  private accept(session: Session) {
    this.token = session.token
    this.renewal = Date.now() + 18_000
    this.fresh(session.snapshot)
  }
  private fresh(snapshot: Snapshot) {
    if (
      snapshot.accountId !== this.device.accountId ||
      !snapshot.devices.some((d) => d.role === 'client' && d.endpointId === this.device.id && !d.suspended)
    )
      throw new DirectoryError('forbidden')
    if (!this.stopped) clearRemovedGrants(this.value.snapshot, this.device.id, snapshot)
    this.lastSeen = Date.now()
    this.publish({ snapshot, status: 'current' })
    clearTimeout(this.timeout)
    if (!this.stopped) this.timeout = setTimeout(() => this.unavailable(), 15000)
    return snapshot
  }
  private unavailable() {
    if (this.value.status !== 'denied')
      this.publish({ ...this.value, status: 'offline', message: messages.unavailable })
  }
  valid = () =>
    !this.stopped &&
    this.value.status === 'current' &&
    Date.now() >= this.lastSeen &&
    Date.now() - this.lastSeen < 15000
  private async update(): Promise<Snapshot> {
    if (this.token && Date.now() < this.renewal && Date.now() >= this.lastSeen) {
      try {
        const reply = await requestDirectory({ kind: 'sync' }, this.token)
        if (reply.kind === 'snapshot') return this.fresh(reply.snapshot)
      } catch (error) {
        if (!(error instanceof DirectoryError && error.code === 'unauthorized')) throw error
        // A restarted gateway can forget the token. Stop using its lease
        // before re-proving the device, even if that proof later times out.
        this.token = undefined
        this.unavailable()
      }
    }
    const result = await prove(this.device)
    if (this.stopped) throw new DirectoryError('unauthorized')
    this.accept(result)
    return result.snapshot
  }
  private refresh = (): Promise<Snapshot> => {
    if (this.stopped || this.value.status === 'denied') return Promise.reject(new DirectoryError('unauthorized'))
    if (this.inflight) return this.inflight
    clearTimeout(this.timer)
    let retrySoon = false
    this.inflight = this.update()
      .catch((error) => {
        if (error instanceof DirectoryError && (error.code === 'unauthorized' || error.code === 'forbidden')) {
          this.token = undefined
          if (!this.stopped) clearRemovedGrants(this.value.snapshot, this.device.id, null)
          this.publish({
            status: 'denied',
            snapshot: null,
            message: 'This device was signed out or suspended. Sign in again to pair a new device.'
          })
        } else if (error instanceof DirectoryError && error.code === 'unavailable' && this.valid()) {
          // A missed poll does not invalidate a live grant. Only fresh()
          // can extend the original deadline. Offline events still detach.
          retrySoon = true
        } else this.unavailable()
        throw error
      })
      .finally(() => {
        this.inflight = undefined
        if (!this.stopped && this.value.status !== 'denied') {
          const interval =
            this.value.status === 'offline'
              ? 6200
              : retrySoon
                ? 1300
                : this.value.snapshot?.pending.length
                  ? 1700
                  : document.hidden
                    ? 9000
                    : 4200
          this.timer = setTimeout(this.retry, interval + Math.random() * 300)
        }
      })
    return this.inflight
  }
  retry = () => {
    void this.refresh().catch(() => {})
  }
  request: DirectoryRequest = async (call) => {
    if (call.kind === 'sync') {
      if (this.inflight) await this.inflight
      return { kind: 'snapshot', snapshot: await this.refresh() }
    }
    if (!this.valid() || !this.token) await this.refresh()
    if (!this.valid() || !this.token) throw new DirectoryError('unauthorized')
    const result = await requestDirectory(call, this.token)
    if (this.stopped) throw new DirectoryError('unauthorized')
    if (['preferences', 'decide', 'forget', 'suspend', 'redeem'].includes(call.kind)) this.retry()
    return result
  }
  private wake = () => {
    if (!document.hidden) {
      if (!this.valid()) this.unavailable()
      this.retry()
    }
  }
  private offline = () => this.unavailable()
  start = () => {
    this.retry()
    document.addEventListener('visibilitychange', this.wake)
    window.addEventListener('pageshow', this.wake)
    window.addEventListener('online', this.wake)
    window.addEventListener('offline', this.offline)
    return this.stop
  }
  stop = () => {
    this.stopped = true
    clearTimeout(this.timer)
    clearTimeout(this.timeout)
    document.removeEventListener('visibilitychange', this.wake)
    window.removeEventListener('pageshow', this.wake)
    window.removeEventListener('online', this.wake)
    window.removeEventListener('offline', this.offline)
  }
  async forget() {
    this.stop()
    // Drop the persistent enrolment including pending invitations, previous
    // bindings and push delivery. A later sign-in pairs a new key.
    if (!this.token) return false
    try {
      const result = await requestDirectory({ kind: 'forget', endpointId: this.device.id }, this.token)
      return result.kind === 'ok'
    } catch {
      return false
    } finally {
      this.token = undefined
    }
  }
}
