import type { SessionCheckoutsSource } from '../app-source/session-checkouts-source'
import type { EngineEvent, Snapshot, WorkspaceCheckout, WorkspaceCheckoutEntry } from '../generated/contracts'

export type SessionCheckoutsTransport = {
  /** Every active Session's workspace checkout, read from Git once per workspace. */
  read: () => Promise<WorkspaceCheckoutEntry[]>
  /** Calls back when the window takes focus: a branch may have changed in a terminal meanwhile. */
  onFocus: (listener: () => void) => () => void
}

const settled = new Set(['completed', 'failed', 'interrupted'])

/**
 * The activity cards' branches. While watched, the engine reads every workspace's HEAD again when
 * watching starts, when the listed Sessions bring a workspace the last list did not have (a new
 * Session, or one restored to a workspace that had left), after a branch switch or a settled
 * Turn (an agent may switch branches), and when the window takes focus. A Turn still working
 * reads nothing. Reads never overlap: a
 * request during one runs once after it. A read that finds what is shown publishes nothing, and
 * an unchanged checkout keeps its object, so unchanged cards do not render again.
 */
export class RealSessionCheckouts implements SessionCheckoutsSource {
  private value: ReadonlyMap<string, WorkspaceCheckout> = new Map()
  private readonly listeners = new Set<() => void>()
  /** The workspaces of the Sessions listed last; a workspace missing from it is read. */
  private listed = new Set<string>()
  private watchers = 0
  private stopFocus?: () => void
  private reading = false
  private again = false
  private closed = false
  private readonly transport: SessionCheckoutsTransport

  constructor(transport: SessionCheckoutsTransport) {
    this.transport = transport
  }

  read = () => this.value

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  watch = () => {
    this.watchers++
    if (this.watchers === 1) {
      this.stopFocus = this.transport.onFocus(this.refresh)
      this.refresh()
    }
    let released = false
    return () => {
      if (released) return
      released = true
      this.watchers--
      if (!this.watchers) {
        this.stopFocus?.()
        this.stopFocus = undefined
      }
    }
  }

  /** Every change to the listed Sessions arrives here before its event. */
  snapshot(value: Pick<Snapshot, 'sessions'>) {
    const next = new Set<string>()
    let fresh = false
    for (const { workspace } of value.sessions) {
      if (!workspace) continue
      next.add(workspace)
      if (!this.listed.has(workspace)) fresh = true
    }
    this.listed = next
    if (fresh) this.refresh()
  }

  event({ update }: EngineEvent) {
    if (update.kind === 'checkoutSwitched' || (update.kind === 'turnChanged' && settled.has(update.turn.status)))
      this.refresh()
  }

  resync() {
    this.listed = new Set()
    this.refresh()
  }

  close() {
    this.closed = true
    this.stopFocus?.()
    this.listeners.clear()
  }

  private refresh = () => {
    if (this.closed || !this.watchers) return
    if (this.reading) {
      this.again = true
      return
    }
    this.reading = true
    this.transport
      .read()
      .then((entries) => this.publish(entries))
      // A failed read keeps what is shown; the next trigger reads again.
      .catch(() => undefined)
      .finally(() => {
        this.reading = false
        if (this.again) {
          this.again = false
          this.refresh()
        }
      })
  }

  private publish(entries: WorkspaceCheckoutEntry[]) {
    if (this.closed) return
    const previous = this.value
    const next = new Map<string, WorkspaceCheckout>()
    let changed = entries.length !== previous.size
    for (const { workspace, checkout } of entries) {
      const shown = previous.get(workspace)
      const same =
        shown?.label === checkout.label &&
        shown.isWorktree === checkout.isWorktree &&
        shown.detached === checkout.detached
      next.set(workspace, same ? shown : checkout)
      if (!same) changed = true
    }
    if (!changed) return
    this.value = next
    for (const listener of this.listeners) listener()
  }
}
