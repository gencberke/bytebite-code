import type { HistoryReader } from '../app-source/history-reader'
import type { EngineUpdate, SessionControl } from '../generated/contracts'
import type { HistoryReadPool } from './history-cache-budget.ts'
import { SessionControlState } from './session-control-state.ts'

/**
 * The current controls of the open Session's delegated children that wait on a Request (GEN-69):
 * the parent shows their Requests in its dock and answers them as the child's own. The parent's
 * summary names the children (`childRequests`); each one's pending Requests are read and followed
 * as the open Session's are.
 */
export class ChildRequestControls {
  private controls = new Map<string, SessionControlState>()
  private epoch?: string
  private closed = false
  private readonly reader: HistoryReader
  private readonly reads: HistoryReadPool
  private readonly changed: () => void

  constructor(reader: HistoryReader, reads: HistoryReadPool, changed: () => void) {
    this.reader = reader
    this.reads = reads
    this.changed = changed
  }

  /** Follow exactly these children; a child no longer waiting is let go. */
  follow(epoch: string | undefined, sessionIds: readonly string[]) {
    if (this.closed) return
    if (epoch !== this.epoch) {
      this.clear()
      this.epoch = epoch
    }
    if (!epoch) return
    let removed = false
    for (const [id, control] of this.controls) {
      if (sessionIds.includes(id)) continue
      control.close()
      this.controls.delete(id)
      removed = true
    }
    for (const id of sessionIds) {
      if (this.controls.has(id)) continue
      const control: SessionControlState = new SessionControlState(epoch, id, this.reads, this.changed, () => {
        // A gap in its Requests reads the child's control again.
        if (this.controls.get(id) !== control) return
        this.controls.delete(id)
        this.changed()
      })
      this.controls.set(id, control)
      // Keep the child subscribed even when this first read was interrupted.
      // The next matching update can recover it without a new parent notice.
      void control.refresh(() => this.reader.control(id)).catch(() => {})
    }
    if (removed) this.changed()
  }

  /** The children's controls, in the order the parent names them. */
  read(sessionIds: readonly string[]): SessionControl[] {
    return sessionIds.flatMap((id) => {
      const control = this.controls.get(id)?.read()
      return control ? [control] : []
    })
  }

  async refresh(ids?: ReadonlySet<string>) {
    for (const [id, control] of [...this.controls]) {
      if (!ids || ids.has(id)) await control.refresh(() => this.reader.control(id))
    }
  }

  event(sequence: number, update: EngineUpdate) {
    for (const control of this.controls.values()) control.event(sequence, update)
  }

  /** A connection gap retires every child's control; the next follow reads them again. */
  clear() {
    for (const control of this.controls.values()) control.close()
    this.controls.clear()
  }

  close() {
    this.closed = true
    this.clear()
  }
}
