import type { EngineUpdate } from '../generated/contracts'
import type { SessionHistoryState } from './session-history-state.ts'

type Held = { view: SessionHistoryState; mounts: number; error?: string }

/**
 * The histories of delegated children the open Session shows in its Subagents tab (GEN-69): a
 * child's work lives in its own Session and is read from there page by page, never copied into the
 * parent's. A view lives while a reader has it mounted and follows the connection's events; a
 * connection gap or a failed read retires it, and its readers take a new one.
 */
export class DelegatedChildHistories {
  private held = new Map<string, Held>()
  private revisionValue = 0
  /** A reader asked while the connection had no history to give; the next reset hands it one. */
  private waiting = false
  private listeners = new Set<() => void>()
  private readonly make: (sessionId: string, failed: (error: unknown) => void) => SessionHistoryState | undefined

  constructor(make: (sessionId: string, failed: (error: unknown) => void) => SessionHistoryState | undefined) {
    this.make = make
  }

  revision = () => this.revisionValue
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  /** The child's history, made on its first read; `undefined` while the connection has none. */
  acquire(sessionId: string): SessionHistoryState | undefined {
    const held = this.held.get(sessionId)
    if (held) return held.view
    let view: SessionHistoryState | undefined = undefined
    view = this.make(sessionId, (error) => {
      const current = this.held.get(sessionId)
      if (!current || current.view !== view) return
      current.error = error instanceof Error ? error.message : String(error)
      this.changed()
    })
    if (view) this.held.set(sessionId, { view, mounts: 0 })
    else this.waiting = true
    return view
  }

  /** Why the child's history could not be read, until Retry. */
  error(sessionId: string) {
    return this.held.get(sessionId)?.error
  }

  mount(sessionId: string, view: SessionHistoryState) {
    const held = this.held.get(sessionId)
    if (held?.view === view) held.mounts++
  }

  /** The last reader gone, the view goes, after StrictMode's immediate remount. */
  unmount(sessionId: string, view: SessionHistoryState) {
    const held = this.held.get(sessionId)
    if (held?.view !== view) return
    held.mounts--
    queueMicrotask(() => {
      if (this.held.get(sessionId) === held && held.mounts <= 0) {
        this.held.delete(sessionId)
        view.close()
      }
    })
  }

  /** Read the child's history again from the start. */
  retry(sessionId: string) {
    const held = this.held.get(sessionId)
    if (!held) return
    this.held.delete(sessionId)
    held.view.close()
    this.changed()
  }

  watches(ids: ReadonlySet<string>) {
    return [...this.held.keys()].some((id) => ids.has(id))
  }

  async refresh(ids?: ReadonlySet<string>) {
    for (const [id, held] of [...this.held]) {
      if (!held.mounts || (ids && !ids.has(id))) continue
      const result = await held.view.refresh()
      if (this.held.get(id) === held && result === 'gap') this.retry(id)
    }
  }

  event(sequence: number, update: EngineUpdate) {
    for (const { view } of this.held.values()) view.event(sequence, update)
  }

  /** A connection gap: every view goes, and its readers take new ones. */
  reset() {
    if (!this.held.size && !this.waiting) return
    this.waiting = false
    for (const { view } of this.held.values()) view.close()
    this.held.clear()
    this.changed()
  }

  private changed() {
    this.revisionValue++
    for (const listener of this.listeners) listener()
  }
}
