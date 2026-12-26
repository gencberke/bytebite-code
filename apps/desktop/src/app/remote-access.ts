import type { RemoteSource, RemoteState, RemoteTransport } from '@/app-source/remote-source'
import type { RemoteHostAction } from '@/generated/contracts'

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

/** One owner per local window.
 * Polls cannot replace a later decision, and turning off can interrupt a slow command. */
export class RemoteAccess implements RemoteSource {
  private state: RemoteState = {}
  private listeners = new Set<() => void>()
  private timer?: ReturnType<typeof setTimeout>
  private revision = 0
  private transport: RemoteTransport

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

  postpone = (requestId: string) => this.publish({ postponed: [...(this.state.postponed ?? []), requestId] })
  review = (requestId: string) =>
    this.publish({ postponed: this.state.postponed?.filter((item) => item !== requestId) })

  acknowledge = () => this.publish({ unapproved: undefined })

  private async refresh() {
    clearTimeout(this.timer)
    const revision = ++this.revision
    try {
      const result = await this.transport.host({ kind: 'status' })
      if (revision !== this.revision) return
      if (result.kind !== 'status') throw new Error()
      this.publish({ status: result.status, stale: false, busy: undefined })
    } catch {
      if (revision !== this.revision) return
      this.publish({
        stale: true,
        busy: undefined,
        ...(this.state.status ? {} : { error: 'Could not read remote access on this computer.' })
      })
    }
    if (
      this.listeners.size &&
      this.state.status &&
      this.state.status.mode !== 'off' &&
      (this.state.status.hostId || this.state.status.mode === 'connecting')
    )
      this.timer = setTimeout(() => void this.refresh(), 2500)
  }

  submit = async (action: RemoteHostAction) => {
    const { busy, status, stale } = this.state
    if (busy && (action.kind !== 'disable' || busy === 'disable')) return
    if (action.kind === 'status') {
      this.publish({ error: undefined })
      return this.refresh()
    }
    if (action.kind === 'decide') {
      if (status?.mode !== 'online' || !status.hostId || stale) return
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
    clearTimeout(this.timer)
    const revision = ++this.revision
    this.publish({ busy: action.kind, error: undefined })
    try {
      await this.transport.host(action)
      if (revision !== this.revision) return
    } catch (error) {
      if (revision !== this.revision) return
      const message = error instanceof Error ? error.message : String(error)
      this.publish(action.kind === 'decide' && action.approve ? { unapproved: message } : { error: message })
    }
    await this.refresh()
  }
}
