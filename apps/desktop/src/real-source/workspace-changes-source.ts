import { foldersOverlap } from './workspace-folders.ts'
import type { EngineEvent, Snapshot, WorkspaceChangesSnapshot } from '../generated/contracts'
import type { WorkspaceChangesSource, WorkspaceChangesState } from '../app-source/workspace-changes-source'

/** Reads running at once across Sessions; the engine has no permits of its own for these Git reads. */
const maxReads = 2
/** Sessions whose last result is kept for a switch back. */
const cachedSessions = 8
/** A result younger than this is current enough for a Session switch or window focus (T3 Code's floor). */
export const revalidateFloorMs = 10_000
/** The engine ends a read after 15 seconds; a reply that has not arrived shortly after is lost. */
export const readDeadlineMs = 17_000
export const readTimedOut = 'Reading Changes took too long.'

type Query = (sessionId: string, countsOnly: boolean) => Promise<WorkspaceChangesSnapshot>

/** The host has no read limit. All Changes views in a window share these slots. */
export class WorkspaceChangeReads {
  private active = new Set<{ id: string; current: () => boolean }>()
  private waiting = new Set<() => void>()

  acquire(id: string, current: () => boolean, resume: () => void) {
    if (this.active.size >= maxReads || [...this.active].some((read) => read.id === id && read.current())) {
      this.waiting.add(resume)
      return
    }
    this.waiting.delete(resume)
    const read = { id, current }
    this.active.add(read)
    return () => {
      this.active.delete(read)
      const waiting = [...this.waiting]
      this.waiting.clear()
      for (const retry of waiting) retry()
    }
  }

  cancel(resume: () => void) {
    this.waiting.delete(resume)
  }
}

type Options = {
  reads?: WorkspaceChangeReads
  /** Window focus; it revalidates the shown result while a panel or the inspector reads this source. */
  onFocus?: (listener: () => void) => () => void
  now?: () => number
  /** Runs `callback` after `ms` unless the returned cancel runs first. */
  delay?: (callback: () => void, ms: number) => () => void
}

const timeout = (callback: () => void, ms: number) => {
  const timer = setTimeout(callback, ms)
  return () => clearTimeout(timer)
}

/**
 * Whether a read for the Session's current binding is under way. A read begun before a reconnect
 * or a workspace change is discarded when it ends and does not hold back the read that replaces it.
 */
const reading = (entry: Entry) => entry.running?.generation === entry.generation

/** One Session's last result, its read and its trailing refresh. */
type Entry = {
  state: WorkspaceChangesState
  /** Bumped when the Session's binding changes, so a read started before it is discarded. */
  generation: number
  /** The read under way and the generation it reads for; an older generation's read blocks nothing. */
  running?: { countsOnly: boolean; generation: number }
  queued: boolean
  /** When the shown result's read started; none when it is known to be out of date. */
  readAt?: number
  /** The workspace the shown result describes. */
  workspace?: string
}

/**
 * Current workspace Changes per Session. Each Session keeps its last result and has at most one
 * read and one trailing refresh. A switch shows the kept result while it is revalidated, and a
 * read of another Session holds up the selected one only through the shared read limit.
 */
export class RealWorkspaceChanges implements WorkspaceChangesSource {
  private state: WorkspaceChangesState = { pending: false }
  private listeners = new Set<() => void>()
  private context?: Pick<Snapshot, 'epoch' | 'sessions'>
  private settledPositions = new Map<string, number>()
  private readonly entries = new Map<string, Entry>()
  private selected?: string
  private readonly reads: WorkspaceChangeReads
  private showingChanges = false
  private closed = false
  private readonly query: Query
  private readonly now: () => number
  private readonly delay: NonNullable<Options['delay']>
  private readonly onFocus: Options['onFocus']
  /** Listening to window focus only while something shows Changes. */
  private stopFocus?: () => void

  constructor(
    query: Query,
    { onFocus, now = Date.now, delay = timeout, reads = new WorkspaceChangeReads() }: Options = {}
  ) {
    this.reads = reads
    this.query = query
    this.now = now
    this.delay = delay
    this.onFocus = onFocus
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish() {
    const entry = this.selected ? this.entries.get(this.selected) : undefined
    const next = entry?.state ?? (this.state.sessionId || this.state.pending ? { pending: false } : this.state)
    if (next === this.state) return
    this.state = next
    for (const listener of this.listeners) listener()
  }
  private update(entry: Entry, state: WorkspaceChangesState) {
    entry.state = state
    this.publish()
  }
  /** Marks a result as revalidating and asks for one trailing read. */
  private queue(entry: Entry) {
    entry.queued = true
    const { sessionId, pending, snapshot, countsOnly } = entry.state
    if (!pending) this.update(entry, { sessionId, pending: true, snapshot, countsOnly })
  }
  private drop(id: string) {
    const entry = this.entries.get(id)
    if (!entry) return
    entry.generation++
    this.entries.delete(id)
  }

  snapshot(value: Pick<Snapshot, 'epoch' | 'sessions'>) {
    if (this.closed) return
    const epoch = this.context?.epoch
    this.context = value
    if (epoch !== value.epoch) this.settledPositions.clear()
    for (const [id, entry] of [...this.entries]) {
      const workspace = value.sessions.find((session) => session.id === id)?.workspace
      const rebound = workspace !== undefined && entry.workspace !== undefined && workspace !== entry.workspace
      if (epoch === value.epoch && !rebound) continue
      if (id !== this.selected) {
        this.drop(id)
        continue
      }
      entry.generation++
      entry.workspace = workspace
      entry.readAt = undefined
      entry.queued = true
      this.update(entry, { sessionId: id, pending: true })
    }
    this.pump()
  }
  event(value: EngineEvent) {
    const update = value.update
    if (update.kind === 'sessionRemoved') {
      this.settledPositions.delete(update.sessionId)
      this.drop(update.sessionId)
      if (this.selected === update.sessionId) {
        this.selected = undefined
        this.publish()
      }
    } else if (update.kind === 'checkoutSwitched') {
      for (const id of update.sessionIds) this.invalidate(id)
    } else if (update.kind === 'turnChanged' && ['completed', 'failed', 'interrupted'].includes(update.turn.status)) {
      const { sessionId, position } = update.turn
      if (position <= (this.settledPositions.get(sessionId) ?? -1)) return
      const sessions = this.context?.sessions
      const origin = sessions?.find((session) => session.id === sessionId)?.workspace
      if (!origin) return
      let affected = false
      for (const [id, entry] of [...this.entries]) {
        const workspace = sessions?.find((session) => session.id === id)?.workspace ?? entry.workspace
        if (!workspace || !foldersOverlap(origin, workspace)) continue
        affected = true
        this.invalidate(id)
      }
      if (affected) this.settledPositions.set(sessionId, position)
    }
  }
  /** The selected Session reads again now; another kept result reads again when it is shown. */
  private invalidate(id: string) {
    const entry = this.entries.get(id)
    if (!entry) return
    entry.readAt = undefined
    if (id === this.selected) this.refresh()
  }
  resync() {
    this.context = undefined
    for (const id of [...this.entries.keys()]) {
      if (id !== this.selected) this.drop(id)
    }
    const entry = this.selected ? this.entries.get(this.selected) : undefined
    if (!entry) return
    entry.generation++
    entry.queued = false
    entry.readAt = undefined
    this.update(entry, { sessionId: this.selected, pending: true })
  }
  open = (sessionId?: string, showingChanges = false) => {
    if (this.closed) return
    const enteringChanges = !!sessionId && showingChanges && !this.showingChanges
    this.showingChanges = !!sessionId && showingChanges
    if (!sessionId) {
      // Nothing shows Changes: release every kept result and discard late replies.
      for (const id of [...this.entries.keys()]) this.drop(id)
      this.selected = undefined
      this.stopFocus?.()
      this.stopFocus = undefined
      this.publish()
      return
    }
    this.stopFocus ??= this.onFocus?.(() => this.focus())
    if (sessionId === this.selected) {
      // An in-flight detail read serves both views. If a counts read is
      // in flight, its reply checks whether the panel needs patch bodies.
      const entry = this.entries.get(sessionId)
      if (enteringChanges && entry && !entry.state.pending) this.refresh()
      return
    }
    this.selected = sessionId
    let entry = this.entries.get(sessionId)
    if (entry) this.entries.delete(sessionId)
    else entry = { state: { sessionId, pending: true }, generation: 0, queued: true }
    this.entries.set(sessionId, entry)
    this.evict()
    const { readAt, queued, state } = entry
    const fresh = readAt !== undefined && this.now() - readAt < revalidateFloorMs && !state.error
    if (!reading(entry) && (queued || state.pending || !fresh || (showingChanges && state.countsOnly)))
      this.queue(entry)
    this.publish()
    this.pump()
  }
  refresh = () => {
    const entry = this.selected ? this.entries.get(this.selected) : undefined
    if (this.closed || !entry) return
    this.queue(entry)
    this.pump()
  }
  /** T3 Code's live refresh: focusing the window revalidates a result older than the floor. */
  private focus() {
    const entry = this.selected ? this.entries.get(this.selected) : undefined
    if (this.closed || !entry || reading(entry) || entry.queued) return
    if (entry.readAt !== undefined && this.now() - entry.readAt < revalidateFloorMs) return
    this.refresh()
  }
  private evict() {
    for (const id of [...this.entries.keys()]) {
      if (this.entries.size <= cachedSessions) return
      if (id !== this.selected) this.drop(id)
    }
  }
  private pump = () => {
    const id = this.selected
    const entry = id ? this.entries.get(id) : undefined
    const context = this.context
    if (this.closed || !id || !entry || !entry.queued || reading(entry) || !context) return
    const token = entry.generation
    const current = () => !this.closed && this.entries.get(id) === entry && entry.generation === token
    const release = this.reads.acquire(id, current, this.pump)
    if (!release) return
    entry.queued = false
    // A Session outside the active list, such as an archived one opened to read, is bound by the engine's reply.
    const workspace = context.sessions.find((session) => session.id === id)?.workspace
    if (workspace !== undefined) entry.workspace = workspace
    const countsOnly = !this.showingChanges
    entry.running = { countsOnly, generation: token }
    entry.readAt = this.now()
    let cancelDeadline = () => {}
    const deadline = new Promise<never>((_, reject) => {
      cancelDeadline = this.delay(() => reject(new Error(readTimedOut)), readDeadlineMs)
    })
    void Promise.resolve()
      .then(() => {
        if (!current()) throw new Error('Superseded')
        return Promise.race([this.query(id, countsOnly), deadline])
      })
      .then((snapshot): WorkspaceChangesState => {
        if (
          snapshot.sessionId !== id ||
          snapshot.epoch !== context.epoch ||
          (workspace !== undefined && snapshot.workspace !== workspace)
        )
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
        cancelDeadline()
        release()
        if (entry.running?.generation === token) entry.running = undefined
        if (current()) this.settle(id, entry, result)
        this.pump()
      })
  }
  private settle(id: string, entry: Entry, result: WorkspaceChangesState) {
    const selected = id === this.selected
    if (selected && !entry.queued && result.countsOnly && this.showingChanges) {
      const data = result.snapshot?.data
      // A clean, unavailable or previewless workspace already has its full result.
      if (data && (data.kind !== 'ready' || data.files.every((file) => file.availability !== 'ready')))
        result.countsOnly = false
      else entry.queued = true
    }
    if (result.snapshot) entry.workspace = result.snapshot.workspace
    if (result.error) entry.readAt = undefined
    if (selected && entry.queued) return
    if (entry.queued) {
      // A Session no longer shown keeps this reply, marked out of date for its next showing.
      entry.queued = false
      entry.readAt = undefined
    }
    this.update(entry, result)
  }
  close() {
    this.closed = true
    this.reads.cancel(this.pump)
    for (const id of [...this.entries.keys()]) this.drop(id)
    this.selected = undefined
    this.context = undefined
    this.state = { pending: false }
    this.settledPositions.clear()
    this.stopFocus?.()
    this.stopFocus = undefined
    this.listeners.clear()
  }
}
