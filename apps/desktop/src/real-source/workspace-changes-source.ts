import { foldersOverlap } from './workspace-folders.ts'
import type { EngineEvent, Snapshot, WorkspaceChangesSnapshot } from '../generated/contracts'
import type { WorkspaceChangesSource, WorkspaceChangesState } from '../app-source/workspace-changes-source'

/** One selected-session cache, one running read and at most one trailing refresh. */
export class RealWorkspaceChanges implements WorkspaceChangesSource {
  private state: WorkspaceChangesState = { pending: false }
  private listeners = new Set<() => void>()
  private context?: Pick<Snapshot, 'epoch' | 'sessions'>
  private settledPositions = new Map<string, number>()
  private generation = 0
  private running = false
  private queued = false
  private showingChanges = false
  private closed = false

  private readonly query: (sessionId: string, countsOnly: boolean) => Promise<WorkspaceChangesSnapshot>
  constructor(query: (sessionId: string, countsOnly: boolean) => Promise<WorkspaceChangesSnapshot>) {
    this.query = query
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish(value: WorkspaceChangesState) {
    this.state = value
    for (const listener of this.listeners) listener()
  }
  snapshot(value: Pick<Snapshot, 'epoch' | 'sessions'>) {
    if (this.closed) return
    const id = this.state.sessionId
    const before = this.context?.sessions.find((session) => session.id === id)?.workspace
    const epoch = this.context?.epoch
    this.context = value
    if (epoch !== value.epoch) this.settledPositions.clear()
    if (!id) return
    const current = value.sessions.find((session) => session.id === id)
    if (!current) this.open()
    else if (epoch !== value.epoch || before !== current.workspace) {
      this.generation++
      this.publish({ sessionId: id, pending: true })
      this.refresh()
    }
  }
  event(value: EngineEvent) {
    const update = value.update
    if (update.kind === 'sessionRemoved') this.settledPositions.delete(update.sessionId)
    const id = this.state.sessionId
    if (!id) return
    if (update.kind === 'checkoutSwitched') {
      if (update.sessionIds.includes(id)) this.refresh()
    } else if (update.kind === 'turnChanged' && ['completed', 'failed', 'interrupted'].includes(update.turn.status)) {
      const { sessionId, position } = update.turn
      if (position <= (this.settledPositions.get(sessionId) ?? -1)) return
      const sessions = this.context?.sessions
      const origin = sessions?.find((session) => session.id === sessionId)?.workspace
      const selected = sessions?.find((session) => session.id === id)?.workspace
      if (origin && selected && foldersOverlap(origin, selected)) {
        this.settledPositions.set(sessionId, position)
        this.refresh()
      }
    }
  }
  resync() {
    this.generation++
    this.context = undefined
    this.queued = false
    if (this.state.sessionId) this.publish({ sessionId: this.state.sessionId, pending: true })
  }
  open = (sessionId?: string, showingChanges = false) => {
    if (this.closed) return
    const enteringChanges = !!sessionId && showingChanges && !this.showingChanges
    this.showingChanges = !!sessionId && showingChanges
    if (sessionId === this.state.sessionId) {
      // An in-flight detail read serves both views. If a counts read is
      // in flight, pump checks whether its result needs patch bodies.
      if (enteringChanges && !this.state.pending) this.refresh()
      return
    }
    this.generation++
    this.settledPositions.clear()
    this.queued = !!sessionId
    this.publish({ sessionId, pending: !!sessionId })
    this.pump()
  }
  refresh = () => {
    const { sessionId, pending, snapshot, countsOnly } = this.state
    if (this.closed || !sessionId) return
    this.queued = true
    if (!pending) this.publish({ sessionId, pending: true, snapshot, countsOnly })
    this.pump()
  }
  private pump() {
    const id = this.state.sessionId
    const context = this.context
    if (this.closed || this.running || !this.queued || !id || !context) return
    this.queued = false
    const workspace = context.sessions.find((session) => session.id === id)?.workspace
    if (workspace === undefined) {
      this.open()
      return
    }
    const token = this.generation
    const active = () => !this.closed && this.generation === token && this.state.sessionId === id
    const countsOnly = !this.showingChanges
    this.running = true
    void Promise.resolve()
      .then(() => this.query(id, countsOnly))
      .then((snapshot): WorkspaceChangesState => {
        if (snapshot.sessionId !== id || snapshot.epoch !== context.epoch || snapshot.workspace !== workspace)
          throw new Error('Workspace changed while reading. Refresh to try again.')
        return { sessionId: id, pending: false, snapshot, countsOnly }
      })
      .catch((error): WorkspaceChangesState => ({
        sessionId: id,
        pending: false,
        countsOnly,
        error: error instanceof Error ? error.message : String(error)
      }))
      .then((result) => {
        this.running = false
        if (active() && !this.queued) {
          if (countsOnly && this.showingChanges) {
            const data = result.snapshot?.data
            // A clean, unavailable or previewless workspace already has its full result.
            if (data && (data.kind !== 'ready' || data.files.every((file) => file.availability !== 'ready')))
              result.countsOnly = false
            else this.queued = true
          }
          if (!this.queued) this.publish(result)
        }
        this.pump()
      })
  }
  close() {
    this.closed = true
    this.generation++
    this.queued = false
    this.context = undefined
    this.state = { pending: false }
    this.settledPositions.clear()
    this.listeners.clear()
  }
}
