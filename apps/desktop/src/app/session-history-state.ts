import type { HistoryReader } from '../app-source/history-reader'
import type {
  EngineEvent,
  EngineUpdate,
  HistoryFileChange,
  HistoryItem,
  HistoryItemCollection,
  HistoryQuestionAnswer,
  HistoryQuestionSelection,
  HistoryRequest,
  HistoryTextValue,
  HistoryWindow,
  SessionControl,
  TurnOverview
} from '../generated/contracts'
import { HistoryCacheBudget, HistoryReadPool } from './history-cache-budget.ts'
import { HistoryPageState, HistoryReadScope } from './history-page-state.ts'
import { HistoryTextState } from './history-text-state.ts'
import { HistoryTextResidency } from './history-text-residency.ts'
import { SessionControlState } from './session-control-state.ts'

function itemText(item: HistoryItem): HistoryTextValue[] {
  return [item.text, ...(item.work ? [item.work.title, item.work.output] : [])]
}
function turnText(turn: TurnOverview): HistoryTextValue[] {
  return [
    turn.modelProvider,
    turn.modelId,
    turn.runtimeMode,
    ...(turn.modelEffort ? [turn.modelEffort] : []),
    ...(turn.error ? [turn.error] : []),
    ...(turn.userMessage ? itemText(turn.userMessage) : []),
    ...(turn.openingNotice ? itemText(turn.openingNotice) : []),
    ...(turn.finalAssistantMessage ? itemText(turn.finalAssistantMessage) : [])
  ]
}

/** The one kind each smaller collection of a Turn holds. */
const collectionKind: Record<Exclude<HistoryItemCollection, 'all'>, HistoryItem['kind']> = {
  notices: 'notice',
  plans: 'plan',
  launches: 'subagent'
}
const inCollection = (item: HistoryItem, collection: HistoryItemCollection) =>
  collection === 'all' || item.kind === collectionKind[collection]

/** The most subagents kept at once; the running ones stay past it. */
const subagentTail = { limit: 500, active: (item: HistoryItem) => item.subagent?.state === 'running' }

type TurnCollections = {
  items: Map<HistoryItemCollection, HistoryPageState<HistoryItem>>
  requests?: HistoryPageState<HistoryRequest>
  questions: Map<string, HistoryPageState<HistoryQuestionAnswer>>
  selections: Map<string, HistoryPageState<HistoryQuestionSelection>>
  changes: Map<string, HistoryPageState<HistoryFileChange>>
}

/** Shared selected-view owner; current controls keep advancing while history resynchronizes. */
export class SessionHistoryState {
  readonly control: SessionControlState
  readonly turns: HistoryPageState<TurnOverview>
  readonly text: HistoryTextState
  readonly ordinaryText: HistoryTextResidency
  readonly scope: HistoryReadScope
  private closed = false
  private stale = false
  private through?: number
  private opening?: Promise<void>
  private readonly reader: HistoryReader
  private readonly changed: () => void
  private readonly failed: (error: unknown) => void
  private children = new Map<string, TurnCollections>()
  /** The Session's provider subagents across its Turns, and each one's own work (GEN-308). */
  private subagentPages = new Map<'list' | 'detail', HistoryPageState<HistoryItem>>()
  private subagentWork = new Map<string, HistoryPageState<HistoryItem>>()
  private childrenRevision = 0
  private childrenListeners = new Set<() => void>()
  private textListeners = new Map<string, Set<() => void>>()

  constructor(
    reader: HistoryReader,
    epoch: string,
    sessionId: string,
    budget: HistoryCacheBudget,
    reads: HistoryReadPool,
    changed: () => void,
    textChanged: (id?: string) => void,
    failed: (error: unknown) => void,
    initialControl?: SessionControl
  ) {
    this.reader = reader
    this.changed = changed
    this.failed = failed
    this.control = new SessionControlState(epoch, sessionId, reads, changed, () => {
      if (!this.closed) failed(new Error('Current controls require resynchronization'))
    })
    if (initialControl) this.control.adopt(initialControl, false)
    this.text = new HistoryTextState(
      epoch,
      sessionId,
      (id, ref, window) => reader.text(id, ref, window),
      (id) => {
        textChanged(id)
        if (id) for (const listener of this.textListeners.get(id) ?? []) listener()
        else for (const listeners of this.textListeners.values()) for (const listener of listeners) listener()
      },
      budget,
      reads
    )
    this.ordinaryText = new HistoryTextResidency(this.text, budget, (id, listener) => this.subscribeText(id, listener))
    this.scope = new HistoryReadScope(epoch, sessionId, (reason) => this.suspend(reason), budget, reads)
    this.turns = new HistoryPageState(
      this.scope,
      null,
      async (window) => {
        const page = await reader.turns(sessionId, window)
        // Initial timeline and control reads run together. A page can
        // predate the control, so start the first replay at the earlier read.
        this.through ??= page.sequence
        return page
      },
      (update) => (update.kind === 'turnChanged' ? update.turn : undefined),
      changed
    )
  }

  onReconnect = (listener: () => void) => this.reader.onReconnect?.(listener)

  /** A navigator lookup never installs a page in the transcript or changes its cursors. */
  async turnAt(position: number, signal: AbortSignal) {
    if (this.closed || signal.aborted) return
    const page = new HistoryPageState(
      this.scope,
      null,
      (window) => this.reader.turns(this.scope.sessionId, window),
      (update) => (update.kind === 'turnChanged' ? update.turn : undefined)
    )
    const close = () => page.close()
    signal.addEventListener('abort', close, { once: true })
    try {
      if (!(await page.request({ kind: 'atTurn', position }))) return
      const [turn] = page.entries()
      if (turn?.position === position) return turn
    } finally {
      signal.removeEventListener('abort', close)
      close()
    }
  }

  private collections(turnId: string) {
    if (this.closed) throw new Error('History view is closed')
    let collections = this.children.get(turnId)
    if (!collections) {
      collections = { items: new Map(), questions: new Map(), selections: new Map(), changes: new Map() }
      this.children.set(turnId, collections)
    }
    return collections
  }

  items(turnId: string, collection: HistoryItemCollection) {
    const children = this.collections(turnId)
    let page = children.items.get(collection)
    if (!page) {
      page = new HistoryPageState(
        this.scope,
        turnId,
        (window) => this.reader.items(this.scope.sessionId, turnId, collection, window),
        (update, lookup) => {
          // A subagent's own Items are its activity, read by the child (GEN-308).
          if (update.kind === 'itemChanged')
            return update.item.turnId === turnId && !update.item.childItemId && inCollection(update.item, collection)
              ? update.item
              : undefined
          if (update.kind !== 'contentAppended') return undefined
          const item = lookup(update.itemId)
          if (!item || item.turnId !== turnId || !inCollection(item, collection)) return undefined
          if (update.field === 'text') return { ...item, text: update.value }
          if (!item.work) return undefined
          return {
            ...item,
            work: {
              ...item.work,
              output: update.value,
              outputDroppedBytes: update.outputDroppedBytes ?? item.work.outputDroppedBytes
            }
          }
        },
        undefined,
        // A Turn's launches are read whole, as the Session's list is.
        collection === 'launches' ? subagentTail : undefined
      )
      children.items.set(collection, page)
    }
    return page
  }

  /** The Session's subagents, whichever Turn launched them and whether it is loaded (GEN-308). */
  subagents(view: 'list' | 'detail' = 'list') {
    if (this.closed) throw new Error('History view is closed')
    const existing = this.subagentPages.get(view)
    if (existing) return existing
    const page = new HistoryPageState<HistoryItem>(
      this.scope,
      this.scope.sessionId,
      (window) => this.reader.subagents(this.scope.sessionId, window, view === 'list'),
      (update) => (update.kind === 'itemChanged' && update.item.kind === 'subagent' ? update.item : undefined),
      undefined,
      view === 'list' ? subagentTail : undefined
    )
    this.subagentPages.set(view, page)
    return page
  }
  releaseSubagents(expected?: HistoryPageState<HistoryItem>, view: 'list' | 'detail' = 'list') {
    const page = this.subagentPages.get(view)
    if (!page || (expected && page !== expected)) return
    page.close()
    this.subagentPages.delete(view)
  }

  /** One subagent's own Items, read by the child rather than by the Turn's pages (GEN-308). */
  subagentActivity(childItemId: string) {
    if (this.closed) throw new Error('History view is closed')
    let page = this.subagentWork.get(childItemId)
    if (!page) {
      page = new HistoryPageState(
        this.scope,
        childItemId,
        (window) => this.reader.subagentActivity(this.scope.sessionId, childItemId, window),
        (update, lookup) => {
          if (update.kind === 'itemChanged') return update.item.childItemId === childItemId ? update.item : undefined
          if (update.kind !== 'contentAppended') return undefined
          const item = lookup(update.itemId)
          if (!item) return undefined
          if (update.field === 'text') return { ...item, text: update.value }
          if (!item.work) return undefined
          return {
            ...item,
            work: {
              ...item.work,
              output: update.value,
              outputDroppedBytes: update.outputDroppedBytes ?? item.work.outputDroppedBytes
            }
          }
        }
      )
      this.subagentWork.set(childItemId, page)
    }
    return page
  }
  releaseSubagentActivity(childItemId: string, expected?: HistoryPageState<HistoryItem>) {
    const page = this.subagentWork.get(childItemId)
    if (!page || (expected && page !== expected)) return
    this.subagentWork.delete(childItemId)
    page.close()
  }

  /** Resolve a displayed receipt entry through the frozen resident ranges. */
  receiptAnchor(
    turnId: string,
    entryId: string
  ): { requestId: string; questionId?: string; selectionId?: string } | undefined {
    const children = this.children.get(turnId)
    if (!children) return
    if (children.requests?.entry(entryId)) return { requestId: entryId }
    for (const [requestId, questions] of children.questions)
      if (questions.entry(entryId)) return { requestId, questionId: entryId }
    for (const [key, selections] of children.selections) {
      if (!selections.entry(entryId)) continue
      const [requestId, questionId] = JSON.parse(key) as [string, string]
      return { requestId, questionId, selectionId: entryId }
    }
  }

  requests(turnId: string) {
    const children = this.collections(turnId)
    return (children.requests ??= new HistoryPageState(
      this.scope,
      turnId,
      (window) => this.reader.requests(this.scope.sessionId, turnId, window),
      (update) => (update.kind === 'requestChanged' && update.history.turnId === turnId ? update.history : undefined)
    ))
  }

  questions(turnId: string, requestId: string) {
    const children = this.collections(turnId)
    let page = children.questions.get(requestId)
    if (!page) {
      page = new HistoryPageState(
        this.scope,
        requestId,
        (window) => this.reader.questions(this.scope.sessionId, requestId, window),
        () => undefined
      )
      children.questions.set(requestId, page)
    }
    return page
  }

  selections(turnId: string, requestId: string, questionId: string) {
    const children = this.collections(turnId),
      key = JSON.stringify([requestId, questionId])
    let page = children.selections.get(key)
    if (!page) {
      page = new HistoryPageState(
        this.scope,
        questionId,
        (window) => this.reader.selections(this.scope.sessionId, requestId, questionId, window),
        () => undefined
      )
      children.selections.set(key, page)
    }
    return page
  }

  changes(turnId: string, itemId: string) {
    const children = this.collections(turnId)
    let page = children.changes.get(itemId)
    if (!page) {
      page = new HistoryPageState(
        this.scope,
        itemId,
        (window) => this.reader.changes(this.scope.sessionId, itemId, window),
        () => undefined
      )
      children.changes.set(itemId, page)
    }
    return page
  }

  /** Mounted consumers observe invalidations and reacquire the current page instance. */
  childRevision = () => this.childrenRevision
  subscribeChildren = (listener: () => void) => {
    if (this.closed) return () => {}
    this.childrenListeners.add(listener)
    return () => {
      this.childrenListeners.delete(listener)
    }
  }
  private childChanged() {
    this.childrenRevision++
    for (const listener of this.childrenListeners) listener()
  }
  releaseItems(turnId: string, collection: HistoryItemCollection, expected?: HistoryPageState<HistoryItem>) {
    const pages = this.children.get(turnId)?.items
    const page = pages?.get(collection)
    if (!page || (expected && page !== expected)) return
    pages!.delete(collection)
    page.close()
  }
  releaseRequests(turnId: string, expected?: HistoryPageState<HistoryRequest>) {
    const children = this.children.get(turnId)
    const page = children?.requests
    if (!page || (expected && page !== expected)) return
    children!.requests = undefined
    page.close()
  }
  releaseQuestions(turnId: string, requestId: string, expected?: HistoryPageState<HistoryQuestionAnswer>) {
    const pages = this.children.get(turnId)?.questions
    const page = pages?.get(requestId)
    if (!page || (expected && page !== expected)) return
    pages!.delete(requestId)
    page.close()
  }
  releaseSelections(
    turnId: string,
    requestId: string,
    questionId: string,
    expected?: HistoryPageState<HistoryQuestionSelection>
  ) {
    const pages = this.children.get(turnId)?.selections
    const key = JSON.stringify([requestId, questionId])
    const page = pages?.get(key)
    if (!page || (expected && page !== expected)) return
    pages!.delete(key)
    page.close()
  }
  releaseChanges(turnId: string, itemId: string, expected?: HistoryPageState<HistoryFileChange>) {
    const pages = this.children.get(turnId)?.changes
    const page = pages?.get(itemId)
    if (!page || (expected && page !== expected)) return
    pages!.delete(itemId)
    page.close()
  }
  private invalidateChildren(update: EngineUpdate, sequence: number) {
    if (update.kind === 'itemChanged') {
      const children = this.children.get(update.item.turnId)
      const page = children?.changes.get(update.item.id)
      if (!page) return
      void page.refreshVisible(sequence)
    } else if (update.kind === 'requestChanged') {
      const children = this.children.get(update.history.turnId)
      if (!children) return
      let changed = false
      if (children.questions.has(update.history.id)) {
        this.releaseQuestions(update.history.turnId, update.history.id)
        changed = true
      }
      for (const [key, page] of children.selections) {
        const [requestId] = JSON.parse(key) as [string, string]
        if (requestId !== update.history.id) continue
        children.selections.delete(key)
        page.close()
        changed = true
      }
      if (changed) this.childChanged()
    }
  }

  private closeChildren(children: TurnCollections) {
    for (const page of children.items.values()) page.close()
    children.requests?.close()
    for (const page of children.questions.values()) page.close()
    for (const page of children.selections.values()) page.close()
    for (const page of children.changes.values()) page.close()
  }

  retainTurns(ids: Iterable<string>) {
    const keep = new Set(ids)
    this.turns.retain(keep)
    for (const [id, children] of this.children) {
      if (keep.has(id)) continue
      this.children.delete(id)
      this.closeChildren(children)
    }
  }

  /** A newer control alone says nothing about which history pages changed.
   * Commit the replay cursor only after all affected rows accepted the batch. */
  async refresh(): Promise<'current' | 'gap' | 'closed'> {
    // A late first page can predate controls already on screen. Until
    // both reads settle we do not know the earliest safe replay position.
    if (this.opening) await this.opening
    if (this.closed) return 'closed'
    const { sessionId, epoch } = this.scope
    const previous = this.control.read()
    let updates: EngineEvent[] | undefined
    let next: number | undefined
    const changed = await this.control.refresh(async () => {
      if (!this.reader.resume || this.through === undefined || !this.turns.loaded())
        return this.reader.control(sessionId)
      // A delegated child's detail opens only the timeline. Its first page
      // already gives us a replay position, even before the first control.
      const after = previous ? Math.min(previous.sequence, this.through) : this.through
      const result = await this.reader.resume(sessionId, epoch, after)
      updates = result.updates
      next = result.control.sequence
      return result.control
    })
    if (!changed || this.closed) return 'closed'
    if (!updates || next === undefined || this.stale) return 'gap'
    for (const { sequence, update } of updates) {
      if (this.closed || this.stale) return 'closed'
      this.event(sequence, update)
    }
    if (this.closed || this.stale) return 'closed'
    this.through = next
    return 'current'
  }

  /** Each read reports its own failure; a history read never withholds current controls. */
  async open(window: HistoryWindow = { kind: 'latest' }) {
    const report = (error: unknown) => {
      if (!this.closed) this.failed(error)
    }
    const opening = Promise.allSettled([
      ...(this.control.read()
        ? []
        : [this.control.refresh(() => this.reader.control(this.scope.sessionId)).catch(report)]),
      this.turns.request(window).catch(report)
    ]).then(() => {})
    this.opening = opening
    await opening
    if (this.opening === opening) this.opening = undefined
  }
  refreshing() {
    return this.stale
  }
  diagnostics() {
    const collections = [...this.children.entries()].flatMap(([turnId, children]) => [
      ...[...children.items].map(([kind, page]) => ({ kind: `items:${kind}`, parentId: turnId, page })),
      ...(children.requests ? [{ kind: 'requests', parentId: turnId, page: children.requests }] : []),
      ...[...children.questions].map(([parentId, page]) => ({ kind: 'questions', parentId, page })),
      ...[...children.selections].map(([parentId, page]) => ({ kind: 'selections', parentId, page })),
      ...[...children.changes].map(([parentId, page]) => ({ kind: 'changes', parentId, page }))
    ])
    const pages = collections.map(({ page }) => page)
    return {
      sessionId: this.scope.sessionId,
      stale: this.stale,
      turns: this.turns.entries().length,
      turnWindows: this.turns.windows().length,
      childPages: pages.length,
      childEntries: pages.reduce((count, page) => count + page.entries().length, 0),
      childWindows: pages.reduce((count, page) => count + page.windows().length, 0),
      activeOutputs: [...this.children.values()].flatMap((children) =>
        (children.items.get('all')?.entries() ?? [])
          .filter((item) => item.work && !item.completed)
          .map((item) => ({
            id: item.id,
            byteLength: item.work!.output.byteLength,
            revision: item.work!.output.textRef.revision,
            droppedBytes: item.work!.outputDroppedBytes
          }))
      ),
      collections: collections.map(({ kind, parentId, page }) => {
        const windows = page.windows()
        const first = windows.toSorted(
          (a, b) =>
            (page.entry(a.ids[0] ?? '')?.position ?? Infinity) - (page.entry(b.ids[0] ?? '')?.position ?? Infinity)
        )[0]
        const last = windows.toSorted(
          (a, b) => (page.entry(b.ids.at(-1) ?? '')?.position ?? -1) - (page.entry(a.ids.at(-1) ?? '')?.position ?? -1)
        )[0]
        return {
          kind,
          parentId,
          visibleAnchorId: page.visibleAnchorId(),
          entries: page.entries().length,
          windows: windows.length,
          firstId: page.entries()[0]?.id,
          lastId: page.entries().at(-1)?.id,
          hasOlder: !!first?.hasOlder,
          hasNewer: !!last?.hasNewer
        }
      })
    }
  }
  subscribeText(id: string, listener: () => void) {
    const listeners = this.textListeners.get(id) ?? new Set<() => void>()
    this.textListeners.set(id, listeners)
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
      if (!listeners.size) this.textListeners.delete(id)
    }
  }

  private readonly findListeners = new Set<() => void>()
  private readonly excludedLiveFindItems = new Set<string>()

  watchFind(listener: () => void) {
    this.findListeners.add(listener)
    return () => {
      this.findListeners.delete(listener)
    }
  }

  /** Caller validates connection continuity before delivering events to this view. */
  event(sequence: number, update: EngineUpdate) {
    if (this.closed) return
    if (update.kind === 'sessionRemoved' && update.sessionId === this.scope.sessionId) {
      this.close()
      return
    }
    const ownSummary = update.kind === 'sessionChanged' && update.session.id === this.scope.sessionId
    const worktreeBefore = ownSummary ? this.control.read()?.summary.worktree?.state : undefined
    this.control.event(sequence, update)
    // A new worktree exists only once Git made it, so the checkout read while it was being
    // created is empty; read the control again for its checkout (GEN-74).
    if (
      ownSummary &&
      worktreeBefore !== undefined &&
      worktreeBefore !== 'ready' &&
      update.session.worktree?.state === 'ready'
    )
      void this.control
        .refresh(() => this.reader.control(this.scope.sessionId))
        .catch((error: unknown) => {
          if (!this.closed) this.failed(error)
        })
    if (this.stale) return
    if ('sessionId' in update && update.sessionId === this.scope.sessionId) this.invalidateChildren(update, sequence)
    // Retained append provenance and text must be ready before Item-page subscribers render it.
    if (update.kind === 'contentAppended' && update.sessionId === this.scope.sessionId) {
      try {
        this.text.append(update, sequence)
      } catch (error) {
        this.suspend(error)
        return
      }
    }
    this.scope.event(sequence, update)
    if (this.stale || !('sessionId' in update) || update.sessionId !== this.scope.sessionId) return
    let findChanged = false
    if (update.kind === 'itemChanged') {
      const { id, kind, completed, childItemId } = update.item
      findChanged = !childItemId && (kind === 'userMessage' || kind === 'assistantMessage' || kind === 'plan')
      if (completed || findChanged) this.excludedLiveFindItems.delete(id)
      else this.excludedLiveFindItems.add(id)
    } else if (update.kind === 'contentAppended') {
      // An Item already running when this view opened may not have delivered its header.
      findChanged = update.field === 'text' && !this.excludedLiveFindItems.has(update.itemId)
    }
    if (findChanged) for (const listener of this.findListeners) listener()
    try {
      if (update.kind !== 'contentAppended') {
        const values =
          update.kind === 'itemChanged'
            ? itemText(update.item)
            : update.kind === 'turnChanged'
              ? turnText(update.turn)
              : update.kind === 'requestChanged'
                ? [
                    update.history.title,
                    update.history.subject,
                    ...(update.history.selectedOptionLabel ? [update.history.selectedOptionLabel] : [])
                  ]
                : []
        for (const value of values) this.text.refresh(value, sequence)
      }
    } catch (error) {
      this.suspend(error)
    }
  }

  /** Freeze the validated display at a history gap; the connection owns replacement around its anchor. */
  suspend(reason: unknown) {
    if (this.closed || this.stale) return
    this.stale = true
    this.scope.invalidate()
    this.text.suspend()
    this.changed()
    this.failed(reason)
  }
  /** Global gaps also retire actionable controls until a new control read is coherent. */
  disconnect() {
    if (this.closed) return
    this.control.close()
    this.suspend(new Error('Connection requires resynchronization'))
  }
  close() {
    if (this.closed) return
    this.closed = true
    this.scope.invalidate()
    this.control.close()
    for (const children of this.children.values()) this.closeChildren(children)
    this.children.clear()
    for (const page of this.subagentPages.values()) page.close()
    this.subagentPages.clear()
    for (const page of this.subagentWork.values()) page.close()
    this.subagentWork.clear()
    this.childrenListeners.clear()
    this.turns.close()
    this.ordinaryText.close()
    this.text.reset(this.scope.epoch, this.scope.sessionId)
    this.text.suspend()
    this.textListeners.clear()
    this.findListeners.clear()
    this.excludedLiveFindItems.clear()
  }
}
