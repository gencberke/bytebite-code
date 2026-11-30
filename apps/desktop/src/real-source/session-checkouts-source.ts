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
 * watching starts, when a workspace not seen before appears, after a branch switch or a settled
 * Turn (an agent may switch branches), and when the window takes focus. Reads never overlap: a
 * request during one runs once after it. A read that finds what is shown publishes nothing, and
 * an unchanged checkout keeps its object, so unchanged cards do not render again.
 */
export class RealSessionCheckouts implements SessionCheckoutsSource {
  private value: ReadonlyMap<string, WorkspaceCheckout> = new Map()
  private readonly listeners = new Set<() => void>()
  private readonly seen = new Set<string>()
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

  snapshot(value: Pick<Snapshot, 'sessions'>) {
    if (this.learn(value.sessions.map((session) => session.workspace))) this.refresh()
  }

  event({ update }: EngineEvent) {
    if (
      update.kind === 'checkoutSwitched' ||
      (update.kind === 'turnChanged' && settled.has(update.turn.status)) ||
      (update.kind === 'sessionChanged' && this.learn([update.session.workspace]))
    )
      this.refresh()
  }

  resync() {
    this.seen.clear()
    this.refresh()
  }

  close() {
    this.closed = true
    this.stopFocus?.()
    this.listeners.clear()
  }

  /** Records workspaces; true when one was not seen before. */
  private learn(workspaces: string[]) {
    let fresh = false
    for (const workspace of workspaces) {
      if (!workspace || this.seen.has(workspace)) continue
      this.seen.add(workspace)
      fresh = true
    }
    return fresh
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
      this.seen.add(workspace)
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
