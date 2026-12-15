import type { EngineUpdate, HistoryPage, HistoryWindow } from '../generated/contracts'
import {
  HistoryCacheBudget,
  HistoryCacheLimitError,
  HistoryReadPool,
  historyEncodedBytes
} from './history-cache-budget.ts'

type Update = { sequence: number; update: EngineUpdate }
type Ticket = { generation: number; release: () => void }
type Row = { id: string; position: number }
type TailPolicy<T> = { limit: number; active(row: T): boolean }
type Resident<T> = { value: T; sequence: number }
/** A resident page's cursors, its ids and the request that read it (which tells adjacent pages apart from gaps). */
type Edge = Omit<HistoryPage<never>, 'entries'> & { ids: string[]; window: HistoryWindow }
type Invalidation = 'sessionRemoved' | 'replayOverflow' | 'cacheLimit' | 'invalidProjection'

/** Encoded sizes of immutable resident rows and edges, so unchanged ones are never encoded again. */
const encodedSizes = new WeakMap<object, number>()
function encodedSize(value: object) {
  let bytes = encodedSizes.get(value)
  if (bytes === undefined) {
    bytes = historyEncodedBytes(value)
    encodedSizes.set(value, bytes)
  }
  return bytes
}

/** A single selected view journals history updates once while bounded reads are pending. */
export class HistoryReadScope {
  readonly budget: HistoryCacheBudget
  readonly reads: HistoryReadPool
  private generation = 0
  private suspended = false
  private pending = new Set<Ticket>()
  private waiting = new Set<AbortController>()
  private updates: Update[] = []
  private updateBytes = 0
  private listeners = new Set<(event: Update) => void>()
  readonly epoch: string
  readonly sessionId: string
  private invalidated: (reason: Invalidation) => void

  constructor(
    epoch: string,
    sessionId: string,
    invalidated: (reason: Invalidation) => void,
    budget: HistoryCacheBudget,
    reads: HistoryReadPool
  ) {
    this.epoch = epoch
    this.sessionId = sessionId
    this.invalidated = invalidated
    this.budget = budget
    this.reads = reads
  }
  begin(): Ticket {
    if (this.suspended) throw new Error('History view requires resynchronization')
    const release = this.reads.acquire()
    const ticket = {
      generation: this.generation,
      release: () => {
        release()
        this.pending.delete(ticket)
        if (!this.pending.size) {
          this.updates = []
          this.updateBytes = 0
        }
      }
    }
    this.pending.add(ticket)
    return ticket
  }
  async wait(controller: AbortController): Promise<Ticket | undefined> {
    if (this.suspended) throw new Error('History view requires resynchronization')
    const generation = this.generation
    this.waiting.add(controller)
    let release: (() => void) | undefined
    try {
      release = await this.reads.wait(controller.signal)
    } finally {
      this.waiting.delete(controller)
    }
    if (!release) return undefined
    if (controller.signal.aborted || this.suspended || this.generation !== generation) {
      release()
      return undefined
    }
    const ticket: Ticket = {
      generation,
      release: () => {
        release!()
        this.pending.delete(ticket)
        if (!this.pending.size) {
          this.updates = []
          this.updateBytes = 0
        }
      }
    }
    this.pending.add(ticket)
    return ticket
  }
  valid(ticket: Ticket) {
    return !this.suspended && ticket.generation === this.generation
  }
  later(ticket: Ticket, sequence: number) {
    return this.valid(ticket) ? this.updates.filter((entry) => entry.sequence > sequence) : []
  }
  invalidate() {
    this.generation++
    this.suspended = true
    for (const controller of this.waiting) controller.abort()
    this.waiting.clear()
    this.updates = []
    this.updateBytes = 0
  }
  subscribe(listener: (event: Update) => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }
  event(sequence: number, incoming: EngineUpdate) {
    if (this.suspended) return
    const sessionId =
      incoming.kind === 'sessionChanged'
        ? incoming.session.id
        : 'sessionId' in incoming
          ? incoming.sessionId
          : undefined
    if (sessionId !== this.sessionId) return
    if (incoming.kind === 'sessionRemoved') {
      this.invalidate()
      this.invalidated('sessionRemoved')
      return
    }
    if (!['turnChanged', 'itemChanged', 'requestChanged', 'contentAppended'].includes(incoming.kind)) return
    // Full actionable Requests belong to control state, not the historical replay budget.
    const update = incoming.kind === 'requestChanged' ? { ...incoming, request: null } : incoming
    const entry = { sequence, update }
    try {
      for (const listener of this.listeners) listener(entry)
    } catch (error) {
      this.invalidate()
      this.invalidated(error instanceof HistoryCacheLimitError ? 'cacheLimit' : 'invalidProjection')
      return
    }
    if (!this.pending.size) return
    const bytes = historyEncodedBytes(entry)
    if (this.updates.length >= 512 || this.updateBytes + bytes > 2 * 1024 * 1024) {
      this.invalidate()
      this.invalidated('replayOverflow')
      return
    }
    this.updates.push(entry)
    this.updateBytes += bytes
  }
  usage() {
    return { pending: this.pending.size, replayEvents: this.updates.length, replayBytes: this.updateBytes }
  }
}

/**
 * One generated collection, indexed by app identity. The viewport retains rows
 * explicitly; this never treats a loaded subset as the complete Turn or Session.
 *
 * Shape changes (rows added, released or reordered; windows, edges or refresh
 * state changed) advance the collection version. A streamed fragment changes one
 * row's value without advancing it, so only that row's subscribers render again,
 * at a cost that does not grow with the resident page.
 */
export class HistoryPageState<T extends Row> {
  private rows = new Map<string, Resident<T>>()
  private snapshot: T[] = []
  private index = new Map<string, number>()
  /** Rows whose new values the immutable snapshot takes on when it is next read. */
  private changedValues = new Set<string>()
  private bytes = 0
  private revision = 0
  private shapeRevision = 0
  private listeners = new Set<() => void>()
  private rowListeners = new Map<string, Set<(streamed: boolean) => void>>()
  private edges = new Map<string, Edge>()
  // An empty read can be ready and later signal new rows without owning a cursor edge.
  private emptyRead: 'current' | 'newer' | null = null
  private pending = new Map<string | symbol, Promise<boolean>>()
  private waiting = new Set<AbortController>()
  private lifetime = 0
  private refreshGeneration = 0
  private refreshState: { pending: boolean; error?: string } = { pending: false }
  private lastRefresh?: { window: HistoryWindow; minimumSequence: number }
  private visibleAnchor?: string
  private readonly tail?: TailPolicy<T> & { read: number; settled: number }
  private closed = false
  private collectionRevision: string | null | undefined
  private revisionSequence = 0
  private unsubscribe: () => void
  private scope: HistoryReadScope
  private parentId: string | null
  private readPage: (window: HistoryWindow) => Promise<HistoryPage<T>>
  private project: (update: EngineUpdate, lookup: (id: string) => T | undefined) => T | undefined
  private changed: () => void

  constructor(
    scope: HistoryReadScope,
    parentId: string | null,
    readPage: (window: HistoryWindow) => Promise<HistoryPage<T>>,
    project: (update: EngineUpdate, lookup: (id: string) => T | undefined) => T | undefined,
    changed: () => void = () => {},
    tail?: TailPolicy<T>
  ) {
    this.scope = scope
    this.parentId = parentId
    this.readPage = readPage
    this.project = project
    this.changed = changed
    this.tail = tail && { ...tail, read: 0, settled: 0 }
    this.unsubscribe = scope.subscribe((event) => this.apply(event))
  }
  /** Bound the walk by rows actually read, independently of live additions.
   * A child that settles during the walk can free one slot for an earlier
   * running child. Even continuous turnover can add at most one list's worth. */
  tailReadLimitReached() {
    return !!this.tail && this.tail.read >= this.tail.limit + this.tail.settled
  }
  /** The resident rows in order, an immutable snapshot that is replaced when it is read after a change. */
  entries = () => {
    if (this.changedValues.size) {
      const snapshot = this.snapshot.slice()
      for (const id of this.changedValues) snapshot[this.index.get(id)!] = this.rows.get(id)!.value
      this.snapshot = snapshot
      this.changedValues.clear()
    }
    return this.snapshot
  }
  /**
   * Changes the collection renders: shape changes and value changes other than
   * streamed content. Edge-only changes also need to wake a following viewport.
   * `subscribe` listeners hear every change, streamed content included.
   */
  version = () => this.revision
  /** Changes only when rows are added, released or reordered, or windows or refresh state change. */
  shape = () => this.shapeRevision
  entry(id: string) {
    return this.rows.get(id)?.value
  }
  /** Index in the ordered resident snapshot; distinct from the durable history position. */
  indexOf(id: string) {
    return this.index.get(id) ?? -1
  }
  sequenceFor(id: string) {
    return this.rows.get(id)?.sequence
  }
  /** A row's current value and sequence; the same object until that row changes. */
  resident(id: string): Readonly<Resident<T>> | undefined {
    return this.rows.get(id)
  }
  subscribe = (listener: () => void) => {
    if (this.closed) return () => {}
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  /** Wakes on every change to one row's value, including streamed content the collection skips. */
  subscribeRow(id: string, listener: (streamed: boolean) => void) {
    if (this.closed) return () => {}
    const listeners = this.rowListeners.get(id) ?? new Set<(streamed: boolean) => void>()
    this.rowListeners.set(id, listeners)
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
      if (!listeners.size) this.rowListeners.delete(id)
    }
  }
  windows() {
    return [...this.edges.values()]
  }
  /** A single page that can neither grow from a cursor nor be partially evicted. */
  holdsCompletePage() {
    if (this.tail || this.edges.size !== 1) return false
    const edge = this.edges.values().next().value
    return !!edge && !edge.hasOlder && !edge.hasNewer && edge.ids.length === this.rows.size
  }
  loaded() {
    return this.edges.size > 0 || this.emptyRead !== null
  }
  hasNewerThanEmpty() {
    return this.emptyRead === 'newer'
  }
  refreshing() {
    return this.refreshState
  }
  /**
   * Whether a read of `window` still belongs to the resident revision: a cursor read
   * must continue a resident edge. A refresh that replaces the revision expires the
   * old edges, so a failed edge read is retried from the current edges instead.
   */
  admits(window: HistoryWindow) {
    if (window.kind === 'before') return [...this.edges.values()].some((edge) => edge.beforeCursor === window.cursor)
    if (window.kind === 'after') return [...this.edges.values()].some((edge) => edge.afterCursor === window.cursor)
    return true
  }
  visibleAnchorId() {
    return this.visibleAnchor
  }
  /** Remember real visibility without letting transient layout erase reader intent. */
  setVisibleAnchor(id?: string, passive = false) {
    const anchor = id && this.rows.has(id) ? id : undefined
    if (!anchor || (passive && this.visibleAnchor)) return
    if (anchor === this.visibleAnchor) return
    this.visibleAnchor = anchor
    if (anchor && this.refreshState.pending && this.lastRefresh)
      void this.refreshVisible(this.lastRefresh.minimumSequence)
  }
  refreshVisible(minimumSequence: number) {
    return this.refresh(
      this.visibleAnchor ? { kind: 'around', anchorId: this.visibleAnchor } : { kind: 'first' },
      minimumSequence
    )
  }
  private notifyShape() {
    this.revision++
    this.shapeRevision++
    this.changed()
    for (const listener of this.listeners) listener()
  }
  private cost(rows: Map<string, Resident<T>>, edges: Map<string, Edge>) {
    let bytes = 0
    for (const value of rows.values()) bytes += encodedSize(value)
    for (const value of edges.values()) bytes += encodedSize(value)
    return { bytes, entries: rows.size + edges.size }
  }
  private install(rows: Map<string, Resident<T>>, edges: Map<string, Edge>, emptyRead = this.emptyRead, read = 0) {
    if (this.tail && rows.size > this.tail.limit) {
      // Retire the oldest settled rows first. A child can outlive many later launches.
      const { active, limit } = this.tail
      const ordered = [...rows.values()].sort(
        (a, b) => Number(active(a.value)) - Number(active(b.value)) || a.value.position - b.value.position
      )
      for (const { value } of ordered.slice(0, rows.size - limit)) rows.delete(value.id)
    }
    const cost = this.cost(rows, edges)
    this.scope.budget.replace(this, cost)
    if (this.tail) this.tail.read += read
    this.bytes = cost.bytes
    const previous = this.rows
    if (rows !== previous) {
      this.snapshot = [...rows.values()].map((row) => row.value).sort((a, b) => a.position - b.position)
      this.index = new Map(this.snapshot.map((row, index) => [row.id, index]))
      this.changedValues.clear()
    }
    this.rows = rows
    this.edges = edges
    this.emptyRead = emptyRead
    this.revision++
    this.shapeRevision++
    this.changed()
    for (const listener of this.listeners) listener()
    if (rows !== previous)
      for (const [id, listeners] of [...this.rowListeners])
        if (rows.get(id) !== previous.get(id)) for (const listener of [...listeners]) listener(false)
  }
  /** One row's new value at its unchanged position: no re-sort, and the cost changes by that row's delta. */
  private replaceValue(previous: Resident<T>, resident: Resident<T>, streamed: boolean) {
    const bytes = this.bytes - encodedSize(previous) + encodedSize(resident)
    this.scope.budget.replace(this, { bytes, entries: this.rows.size + this.edges.size })
    this.bytes = bytes
    const id = resident.value.id
    this.rows.set(id, resident)
    this.changedValues.add(id)
    // Page observers still hear every change; the collection version skips streamed content,
    // so a collection rendered from it does not render again.
    if (!streamed) this.revision++
    this.changed()
    for (const listener of this.listeners) listener()
    for (const listener of [...(this.rowListeners.get(id) ?? [])]) listener(streamed)
  }
  private apply(event: Update) {
    if (this.closed) return
    const value = this.project(event.update, (id) => this.rows.get(id)?.value)
    if (!value) return
    const previous = this.rows.get(value.id)
    if (previous && previous.sequence >= event.sequence) return
    // A first report can also settle a row in a page still on its way.
    if (this.tail && !this.tail.active(value) && (!previous || this.tail.active(previous.value))) {
      this.tail.settled = Math.min(this.tail.limit, this.tail.settled + 1)
    }
    if (previous) {
      if (previous.value.position !== value.position) throw new Error('History entity changed its position')
      // Streamed content changes only text values, never what the collection groups or measures by.
      this.replaceValue(previous, { value, sequence: event.sequence }, event.update.kind === 'contentAppended')
    } else {
      if (this.tail) {
        // Membership can change on either side of the cursor. Merge the
        // actual report without inventing a newer edge the store may omit.
        this.install(new Map(this.rows).set(value.id, { value, sequence: event.sequence }), this.edges)
        return
      }
      if (this.emptyRead === 'current') {
        this.emptyRead = 'newer'
        this.notifyShape()
        return
      }
      const edges = new Map(this.edges)
      let changed = false
      for (const [key, edge] of edges) {
        const first = this.rows.get(edge.ids[0] ?? '')?.value.position
        const last = this.rows.get(edge.ids.at(-1) ?? '')?.value.position
        if (first !== undefined && value.position < first && !edge.hasOlder) {
          edges.set(key, { ...edge, hasOlder: true })
          changed = true
        }
        if (last !== undefined && value.position > last && !edge.hasNewer) {
          edges.set(key, { ...edge, hasNewer: true })
          changed = true
        }
      }
      if (changed) this.install(this.rows, edges)
    }
  }
  retain(ids: Iterable<string>) {
    const retained = new Set(ids)
    const rows = new Map([...this.rows].filter(([id]) => retained.has(id)))
    if (this.visibleAnchor && !rows.has(this.visibleAnchor)) this.visibleAnchor = undefined
    const edges = new Map([...this.edges].filter(([, edge]) => edge.ids.every((id) => rows.has(id))))
    if (retained.size && rows.size === this.rows.size && edges.size === this.edges.size) return
    for (const controller of this.waiting) controller.abort()
    this.waiting.clear()
    // Eviction is a lifetime boundary: an old read cannot silently restore released rows.
    this.lifetime++
    this.install(rows, edges)
  }
  clear() {
    for (const controller of this.waiting) controller.abort()
    this.waiting.clear()
    this.lifetime++
    this.visibleAnchor = undefined
    this.collectionRevision = undefined
    this.revisionSequence = 0
    if (this.tail) this.tail.read = this.tail.settled = 0
    this.install(new Map(), new Map(), null)
  }
  close() {
    if (this.closed) return
    this.closed = true
    this.unsubscribe()
    // The parent retires this view atomically. Publishing its empty cache first
    // would briefly unmount displayed rows before the replacement is installed.
    this.listeners.clear()
    this.rowListeners.clear()
    this.clear()
  }
  request(window: HistoryWindow): Promise<boolean> {
    return this.read(window, this.refreshGeneration)
  }
  /** Navigate to a different window. A cancelled or missing destination leaves the current rows intact. */
  replaceAround(anchorId: string, signal: AbortSignal): Promise<boolean> {
    return this.read({ kind: 'around', anchorId }, this.refreshGeneration, undefined, signal)
  }
  /** Refresh a resident window without releasing its validated rows. */
  refresh(window: HistoryWindow, minimumSequence: number): Promise<boolean> {
    if (this.closed) return Promise.resolve(false)
    if (this.lastRefresh && minimumSequence < this.lastRefresh.minimumSequence) return Promise.resolve(false)
    this.lastRefresh = { window, minimumSequence }
    const generation = ++this.refreshGeneration
    // Superseded queued reads need not occupy admission slots; in-flight reads
    // remain counted until their transport promises settle.
    for (const controller of this.waiting) controller.abort()
    this.waiting.clear()
    this.refreshState = { pending: true }
    this.notifyShape()
    return this.read(window, generation, minimumSequence)
      .catch((error: unknown) => {
        if (
          generation === this.refreshGeneration &&
          !this.closed &&
          window.kind === 'around' &&
          typeof error === 'object' &&
          error !== null &&
          'code' in error &&
          error.code === 'entityNotFound' &&
          'sessionId' in error &&
          error.sessionId === this.scope.sessionId &&
          'entityId' in error &&
          error.entityId === window.anchorId
        ) {
          if (this.visibleAnchor === window.anchorId) this.visibleAnchor = undefined
          return this.read({ kind: 'first' }, generation, minimumSequence)
        }
        throw error
      })
      .catch((error: unknown) => {
        if (generation === this.refreshGeneration && !this.closed) {
          this.refreshState = {
            pending: false,
            error:
              error instanceof Error
                ? error.message
                : typeof error === 'object' && error !== null && 'message' in error
                  ? String(error.message)
                  : String(error)
          }
          this.notifyShape()
        }
        return false
      })
      .then((result) => {
        if (generation === this.refreshGeneration && !this.closed && this.refreshState.pending) {
          this.refreshState = result
            ? { pending: false }
            : { pending: false, error: 'This content could not be refreshed. Retry to continue.' }
          this.notifyShape()
        }
        return result
      })
  }
  retryRefresh() {
    return this.lastRefresh
      ? this.refresh(this.lastRefresh.window, this.lastRefresh.minimumSequence)
      : Promise.resolve(false)
  }
  private read(
    window: HistoryWindow,
    refreshGeneration: number,
    minimumSequence?: number,
    navigation?: AbortSignal
  ): Promise<boolean> {
    if (this.closed || navigation?.aborted) return Promise.resolve(false)
    const lifetime = this.lifetime
    // Navigation has its own cancellation and replaces the window; ordinary reads merge and coalesce.
    const key = navigation ? Symbol() : JSON.stringify([lifetime, refreshGeneration, window])
    const existing = this.pending.get(key)
    if (existing) return existing
    const controller = new AbortController()
    this.waiting.add(controller)
    const cancel = () => controller.abort()
    navigation?.addEventListener('abort', cancel, { once: true })
    let ticket: Ticket | undefined
    // A refresh, eviction or reset since the read began supersedes it, whatever it returns.
    const superseded = () =>
      !ticket ||
      controller.signal.aborted ||
      this.closed ||
      lifetime !== this.lifetime ||
      refreshGeneration !== this.refreshGeneration ||
      !this.scope.valid(ticket)
    const promise = this.scope
      .wait(controller)
      .then((acquired) => {
        this.waiting.delete(controller)
        ticket = acquired
        if (superseded()) return undefined
        // A superseded read's failure is discarded too: its cursor may belong to a
        // replaced revision, and reporting it would leave Retry on an expired edge.
        return this.readPage(window).catch((error: unknown) => {
          if (superseded()) return undefined
          throw error
        })
      })
      .then((page) => {
        if (!page || !ticket || superseded()) return false
        if (
          page.epoch !== this.scope.epoch ||
          page.sessionId !== this.scope.sessionId ||
          page.parentId !== this.parentId
        )
          throw new Error('History page response has a different identity')
        const maximum =
          this.parentId === null
            ? window.kind === 'before' || window.kind === 'after' || window.kind === 'atTurn'
              ? 1
              : 3
            : 100
        if (page.entries.length > maximum || historyEncodedBytes(page) > 256 * 1024)
          throw new Error('History page exceeds its wire budget')
        if (!Number.isInteger(page.sequence) || page.sequence < 0 || page.sequence > 0xffffffff)
          throw new Error('Invalid history page sequence')
        if (minimumSequence !== undefined && page.sequence < minimumSequence)
          throw new Error('This content is not up to date. Retry to refresh it.')
        const replaced = this.collectionRevision !== undefined && this.collectionRevision !== page.collectionRevision
        if (replaced && page.sequence < this.revisionSequence) return false
        const replaceWindow = replaced || !!navigation
        const rows = replaceWindow ? new Map<string, Resident<T>>() : new Map(this.rows)
        const ids = new Set<string>()
        let position = -1
        for (const value of page.entries) {
          if (
            ids.has(value.id) ||
            !Number.isInteger(value.position) ||
            value.position <= position ||
            value.position > 0xffffffff
          )
            throw new Error('Invalid history page order')
          position = value.position
          ids.add(value.id)
          const previous = replaced ? undefined : this.rows.get(value.id)
          if (previous && previous.value.position !== value.position)
            throw new Error('History entity changed its position')
          rows.set(
            value.id,
            previous && previous.sequence > page.sequence ? previous : { value, sequence: page.sequence }
          )
        }
        for (const event of this.scope.later(ticket, page.sequence)) {
          const value = this.project(event.update, (id) => rows.get(id)?.value)
          if (!value || !ids.has(value.id)) continue
          const previous = rows.get(value.id)!
          if (previous.value.position !== value.position) throw new Error('History entity changed its position')
          if (previous.sequence < event.sequence) rows.set(value.id, { value, sequence: event.sequence })
        }
        if (navigation && window.kind === 'around' && !ids.has(window.anchorId)) return false
        // A bounded tail walks in one direction. Its last source cursor stays
        // valid even if active children displace every row in that response.
        const edges = replaceWindow || this.tail ? new Map<string, Edge>() : new Map(this.edges)
        const windowKey = JSON.stringify(window)
        if (ids.size) {
          const { entries: _entries, ...edge } = page
          edges.set(windowKey, { ...edge, ids: [...ids], window })
        } else {
          edges.delete(windowKey)
        }
        if (minimumSequence !== undefined && !replaced) {
          const referenced = new Set([...edges.values()].flatMap((entry) => entry.ids))
          for (const id of rows.keys()) if (!referenced.has(id)) rows.delete(id)
        }
        if (replaceWindow) this.lifetime++
        this.install(rows, edges, edges.size ? null : 'current', ids.size)
        this.collectionRevision = page.collectionRevision
        this.revisionSequence = Math.max(this.revisionSequence, page.sequence)
        for (const event of this.scope.later(ticket, page.sequence)) this.apply(event)
        return true
      })
      .finally(() => {
        this.waiting.delete(controller)
        this.pending.delete(key)
        navigation?.removeEventListener('abort', cancel)
        ticket?.release()
      })
    this.pending.set(key, promise)
    return promise
  }
}
