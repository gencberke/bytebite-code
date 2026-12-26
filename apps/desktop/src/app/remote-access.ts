import type { RemoteSource, RemoteState, RemoteTransport } from '@/app-source/remote-source'
import type { RemoteHostAction } from '@/generated/contracts'

const serverKey = 'bytebite.remoteClientOrigin'
export function remoteOrigin(input: string) {
  const text = input.trim()
  const local =
    import.meta.env &&
    import.meta.env.MODE !== 'package' &&
    /^http:\/\/(?:127\.0\.0\.1|\[::1\]|localhost)(?::\d+)?\/?$/i.test(text)
  if (local || /^https:\/\/[^\s/?#@\\]+\/?$/i.test(text)) {
    try {
      return new URL(text).origin
    } catch {
      // Fall through to the same instruction for malformed addresses.
    }
  }
  throw new Error('Enter the HTTPS server address without a path, username, or query.')
}

/** One owner per local window. Passwords never enter the view state.
 * Polls cannot replace a later decision, and turning off can interrupt a slow command. */
export class RemoteAccess implements RemoteSource {
  private state: RemoteState = {}
  private listeners = new Set<() => void>()
  private timer?: ReturnType<typeof setTimeout>
  private revision = 0
  private transport: RemoteTransport
  private googleRevision = 0
  private googleOrigin?: string
  private authorization?: { pollSecret: string; expiresAtMs: number }
  private expiry?: ReturnType<typeof setTimeout>

  constructor(transport: RemoteTransport) {
    this.transport = transport
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    if (this.listeners.size === 1 && !this.state.busy) void this.refresh()
    return () => {
      this.listeners.delete(listener)
      if (!this.listeners.size) clearTimeout(this.timer)
    }
  }

  private publish(patch: Partial<RemoteState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  private async refresh() {
    clearTimeout(this.timer)
    const revision = ++this.revision
    try {
      const result = await this.transport.host({ kind: 'status' })
      if (revision !== this.revision) return
      if (result.kind !== 'status') throw new Error()
      const status = result.status
      const { invitation, registration } = this.state
      const changedAccount =
        registration &&
        status.hostId &&
        (status.origin !== registration.origin || status.username?.toLowerCase() !== registration.username)
      this.publish({
        status,
        ...(changedAccount ? { registration: undefined, recovery: undefined } : {}),
        stale: false,
        busy: undefined,
        invitation:
          status.mode === 'online' &&
          status.hostId === invitation?.hostId &&
          !status.pending.length &&
          invitation &&
          invitation.expiresAtMs > Date.now()
            ? invitation
            : undefined
      })
    } catch {
      if (revision !== this.revision) return
      this.publish({ stale: true, busy: undefined, invitation: undefined })
    }
    if (
      this.listeners.size &&
      this.state.status &&
      this.state.status.mode !== 'off' &&
      (this.state.status.hostId || this.state.status.mode === 'connecting')
    )
      this.timer = setTimeout(() => void this.refresh(), 2500)
  }

  cancelGoogle = (keepServer = false) => {
    this.googleRevision++
    clearTimeout(this.expiry)
    this.authorization = undefined
    if (!keepServer) this.googleOrigin = undefined
    if (this.state.google) this.publish({ google: this.googleOrigin ? 'available' : undefined })
  }

  // Only probe an address committed by the user. Edits invalidate even in-flight responses.
  checkGoogle = async (address: string) => {
    if (this.state.google || this.state.busy) return
    const revision = ++this.googleRevision
    try {
      const origin = remoteOrigin(address)
      const result = await this.transport.host({ kind: 'googleStatus', origin })
      if (revision !== this.googleRevision || result.kind !== 'googleStatus' || !result.enabled) return
      this.googleOrigin = origin
      this.publish({ google: 'available' })
    } catch {
      // Servers without Google support still offer password sign-in.
    }
  }

  beginGoogle = async () => {
    const origin = this.googleOrigin
    if (!origin || this.state.google !== 'available' || this.state.busy) return
    const revision = ++this.googleRevision
    this.publish({ google: 'opening', error: undefined })
    try {
      const result = await this.transport.host({ kind: 'googleBegin', origin })
      if (revision !== this.googleRevision) return
      if (result.kind !== 'googleAuthorization' || !result.pollSecret || !(result.expiresAtMs > Date.now()))
        throw new Error()
      const url = new URL(result.url)
      if (
        url.protocol !== 'https:' ||
        url.host !== 'accounts.google.com' ||
        url.pathname !== '/o/oauth2/v2/auth' ||
        url.username ||
        url.password ||
        url.hash
      )
        throw new Error()
      await this.transport.openAuthorization(url.href)
      if (revision !== this.googleRevision) return
      const { pollSecret, expiresAtMs } = result
      const remaining = expiresAtMs - Date.now()
      if (remaining <= 0) throw new Error()
      this.authorization = { pollSecret, expiresAtMs }
      this.expiry = setTimeout(() => {
        this.resetAuthorization('The Google code expired. Start sign-in again.')
      }, remaining)
      this.publish({ google: 'code' })
    } catch {
      if (revision === this.googleRevision) this.resetAuthorization('Could not start Google sign-in. Try again.')
    }
  }

  private resetAuthorization(error?: string) {
    this.cancelGoogle(true)
    this.publish({ error })
  }

  finishGoogle = async (address: string, label: string, code: string) => {
    const authorization = this.authorization
    if (!authorization) return
    try {
      const origin = remoteOrigin(address)
      if (origin !== this.googleOrigin || authorization.expiresAtMs <= Date.now() || !/^\d{8}$/.test(code))
        throw new Error()
      this.resetAuthorization()
      await this.submit({ kind: 'googleEnable', origin, label, code, pollSecret: authorization.pollSecret })
    } catch {
      this.cancelGoogle()
      this.publish({ error: 'Check the server address and start Google sign-in again.' })
    }
  }

  submit = async (action: RemoteHostAction) => {
    const { busy, status, stale } = this.state
    if (busy && (action.kind !== 'disable' || busy === 'disable')) return
    if (
      this.state.registration &&
      (action.kind === 'enable' || action.kind === 'googleEnable' || action.kind === 'signOut')
    )
      return
    if (action.kind === 'status') {
      this.publish({ error: undefined })
      return this.refresh()
    }
    if (action.kind === 'invite' || action.kind === 'decide') {
      if (status?.mode !== 'online' || !status.hostId || stale) return
      if (action.kind === 'decide') {
        const pending = status.pending.find((item) => item.requestId === action.requestId)
        if (
          !pending ||
          pending.hostId !== status.hostId ||
          pending.clientId !== action.clientId ||
          pending.digits !== action.digits ||
          !/^\d{8}$/.test(action.digits) ||
          pending.expiresAtMs <= Date.now() ||
          (action.approve &&
            (!action.scopes.includes('read') || action.scopes.some((scope) => !pending.scopes.includes(scope))))
        )
          return
      }
    }
    clearTimeout(this.timer)
    const revision = ++this.revision
    let registration: RemoteState['registration']
    try {
      const command = action.kind === 'enable' ? { ...action, origin: remoteOrigin(action.origin) } : action
      if (command.kind === 'enable' && command.register)
        registration = { origin: command.origin, username: command.username.toLowerCase() }
      this.publish({
        busy: action.kind,
        error: undefined,
        invitation: undefined,
        ...(registration && { registration })
      })
      const result = await this.transport.host(command)
      // Disable supersedes network state immediately. It cannot undo account creation.
      // Only the original registration may hand off its one-time code, even after a later status read.
      if (registration && this.state.registration === registration) {
        const recovery =
          result.kind === 'enabled' || result.kind === 'registrationIncomplete' ? result.recoveryCode : null
        this.publish(recovery ? { recovery } : { registration: undefined })
      }
      if (revision !== this.revision) return
      if (result.kind === 'invitation' && result.hostId === status?.hostId) this.publish({ invitation: result })
      if (result.kind === 'registrationIncomplete')
        this.publish({
          error:
            'Your account was created, but this computer could not connect. Save the code, then sign in with your new account.'
        })
    } catch (error) {
      if (registration && this.state.registration === registration) this.publish({ registration: undefined })
      if (revision !== this.revision) return
      this.publish({
        error:
          action.kind === 'googleEnable'
            ? 'Google sign-in failed. Check that you linked Google in the browser and try again.'
            : action.kind === 'enable'
              ? 'Could not connect. Check the server address and account details, then try again.'
              : error instanceof Error
                ? error.message
                : String(error)
      })
    }
    await this.refresh()
  }

  dismissRecovery = () => {
    if (this.state.recovery) this.publish({ registration: undefined, recovery: undefined })
  }

  clientOrigin = () => {
    try {
      return remoteOrigin(localStorage.getItem(serverKey) ?? import.meta.env?.VITE_BYTEBITE_GATEWAY ?? '')
    } catch {
      return ''
    }
  }

  openClient = async (address: string) => {
    const origin = remoteOrigin(address)
    await this.transport.openClient(origin)
    try {
      localStorage.setItem(serverKey, origin)
    } catch {
      // The client remains usable without a remembered address.
    }
  }
}
