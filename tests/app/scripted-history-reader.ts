import type { HistoryReader } from '../../apps/desktop/src/app-source/history-reader.ts'
import type {
  EngineUpdate,
  HistoryFileChange,
  HistoryItem,
  HistoryItemCollection,
  HistoryPage,
  HistoryQuestionAnswer,
  HistoryQuestionSelection,
  HistoryRequest,
  HistoryTextChunk,
  HistoryTextRef,
  HistoryTextValue,
  HistoryTextWindow,
  HistoryWindow,
  SessionControl,
  TurnOverview,
  TurnStatus
} from '../../apps/desktop/src/generated/contracts.ts'
import { gate, historyPage, readError, sessionSummary, textValue, turnOverview } from './scripted-engine-connection.ts'
import type { Gate } from './scripted-engine-connection.ts'

// A `HistoryReader` a test scripts directly, for app modules that take a reader
// (the Session history state, its pages and text residency) without the session
// source or a transport. Its history is plain data the test edits; text bodies are
// stored by text id with a revision that changes on every write, and every text
// value the reader serves carries its body's current preview, size and revision.
// Every read is recorded in `calls`; `hold` and `fail` script individual reads.

const encoder = new TextEncoder()
const decoder = new TextDecoder()
/** Like the host: a text read returns at most 64 KiB, cut at UTF-8 character boundaries. */
const TEXT_CHUNK_BYTES = 64 * 1024
/** Like the host: a text value previews its first 512 bytes. */
const PREVIEW_BYTES = 512

/** One reader method call, with the arguments the app passed. */
export type ReaderCall = { method: keyof HistoryReader; args: unknown[] }
/** A reader method name, or a test of the call. */
export type ReaderMatch = keyof HistoryReader | ((call: ReaderCall) => boolean)
const matches = (match: ReaderMatch, call: ReaderCall) =>
  typeof match === 'string' ? call.method === match : match(call)

type Body = { text: string; revision: string; bytes?: Uint8Array }
type Tracker = { running: number; maximum: number }

/** The UTF-8 prefix of `text` of at most `max` bytes, ending on a character boundary. */
function prefix(text: string, max: number) {
  const data = encoder.encode(text.slice(0, max))
  let end = Math.min(max, data.length)
  while (end < data.length && (data[end] & 0xc0) === 0x80) end--
  return decoder.decode(data.subarray(0, end))
}

/** A Request in a Turn's history; a question Request has `questionCount` questions. */
export function historyRequest(
  turnId: string,
  id: string,
  position: number,
  patch: Partial<HistoryRequest> = {}
): HistoryRequest {
  return {
    id,
    turnId,
    itemId: null,
    position,
    status: 'pending',
    isQuestion: false,
    hasSelectedOption: false,
    responseSubmitted: false,
    uncertain: false,
    title: textValue(`${id}:title`),
    subject: textValue(`${id}:subject`, ''),
    selectedOptionLabel: null,
    questionCount: 0,
    hasAnswers: false,
    ...patch
  }
}

/** One answered question of a question Request. */
export function questionAnswer(
  requestId: string,
  id: string,
  position: number,
  patch: Partial<HistoryQuestionAnswer> = {}
): HistoryQuestionAnswer {
  return {
    id,
    position,
    header: null,
    prompt: textValue(`${requestId}:${id}:prompt`),
    freeText: null,
    skipped: false,
    selectionCount: 0,
    ...patch
  }
}

export class ScriptedHistoryReader implements HistoryReader {
  epoch = 'epoch-1'
  /** The sequence pages and chunks report; `emit` advances it. */
  sequence = 1
  /** Every reader call, in order. */
  readonly calls: ReaderCall[] = []
  /** The bounded collections the reader pages. */
  readonly history = {
    /** Turns of each Session, by Session id. */
    turns: new Map<string, TurnOverview[]>(),
    /** Items of each Turn, by Turn id. */
    items: new Map<string, HistoryItem[]>(),
    /** Historical Requests of each Turn, by Turn id. */
    requests: new Map<string, HistoryRequest[]>(),
    /** Answered questions of each question Request, by Request id. */
    questions: new Map<string, HistoryQuestionAnswer[]>(),
    /** Selected options of each question, by `requestId/questionId`. */
    selections: new Map<string, HistoryQuestionSelection[]>(),
    /** Changed files of each work Item, by Item id. */
    changes: new Map<string, HistoryFileChange[]>()
  }
  /** Fields a Session's control read reports beyond its summary and latest Turn. */
  readonly controls = new Map<string, Partial<SessionControl>>()
  private readonly bodies = new Map<string, Body>()
  private readonly fileRevisions = new Map<string, string>()
  private readonly listeners = new Set<(sequence: number, update: EngineUpdate) => void>()
  private holds: { match: ReaderMatch; gate: Gate; released: boolean }[] = []
  private failures: { match: ReaderMatch; error: unknown }[] = []
  private trackers: { match: ReaderMatch; tracker: Tracker }[] = []
  private revisionCount = 0

  /** Adds a Session with `turns` Turns, oldest first; the latest has `status`. */
  addSession(sessionId: string, { turns = 1, status = 'completed' as TurnStatus } = {}) {
    const rows = Array.from({ length: turns }, (_, index) =>
      turnOverview(sessionId, `${sessionId}-t${index + 1}`, index + 1, index + 1 === turns ? status : 'completed')
    )
    this.history.turns.set(sessionId, rows)
    return rows
  }

  /** Writes a text body under `id` at a new revision; returns its value. */
  setText(id: string, text: string) {
    this.bodies.set(id, { text, revision: `rev-${++this.revisionCount}` })
    return this.value(id)
  }

  /** The stored body of a text id. */
  body(id: string) {
    return this.bodies.get(id)?.text
  }

  /** The current value of a stored text body, as the reader serves it. */
  value(id: string): HistoryTextValue {
    const body = this.bodies.get(id)
    if (!body) throw new Error(`No text body ${id}`)
    const preview = prefix(body.text, PREVIEW_BYTES)
    return {
      preview,
      complete: preview === body.text,
      byteLength: String(Buffer.byteLength(body.text)),
      textRef: { id, revision: body.revision }
    }
  }

  /**
   * Replaces a work Item's changed files; each file keeps its id (`file-<position>`)
   * across revisions, and the list's collection revision changes.
   */
  setChanges(itemId: string, files: { path: string; change: string; diff: string }[]) {
    const revision = `files-${++this.revisionCount}`
    this.fileRevisions.set(itemId, revision)
    this.history.changes.set(
      itemId,
      files.map((file, position) => {
        const id = `file-${position}`
        return {
          id,
          position,
          path: this.setText(`${itemId}:${id}:path`, file.path),
          change: this.setText(`${itemId}:${id}:change`, file.change),
          diff: this.setText(`${itemId}:${id}:diff`, file.diff)
        }
      })
    )
    for (const items of this.history.items.values())
      for (const item of items)
        if (item.id === itemId && item.work) item.work = { ...item.work, changeCount: files.length }
  }

  /** An Item as the reader currently serves it. */
  item(itemId: string): HistoryItem {
    for (const items of this.history.items.values()) {
      const item = items.find((entry) => entry.id === itemId)
      if (item) return this.current(item)
    }
    throw new Error(`No Item ${itemId}`)
  }

  /** Calls `listener` with each update `emit` publishes. */
  listen(listener: (sequence: number, update: EngineUpdate) => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  /** Publishes an update at the next sequence. */
  emit(update: EngineUpdate) {
    this.sequence++
    for (const listener of this.listeners) listener(this.sequence, update)
  }

  /** Replaces a Turn, or appends a new one, and publishes it. */
  changeTurn(turn: TurnOverview) {
    const turns = (this.history.turns.get(turn.sessionId) ?? []).filter((entry) => entry.id !== turn.id)
    this.history.turns.set(
      turn.sessionId,
      [...turns, turn].sort((a, b) => a.position - b.position)
    )
    this.emit({ kind: 'turnChanged', sessionId: turn.sessionId, turn: this.current(turn) })
  }

  /** Holds matching reads made from now until released; their answers arrive on release. */
  hold(match: ReaderMatch) {
    const held = { match, gate: gate(), released: false }
    this.holds.push(held)
    return {
      promise: held.gate.promise,
      release: () => {
        held.released = true
        held.gate.release()
      }
    }
  }

  /** Fails matching reads with `error` until the returned stop is called. */
  fail(match: ReaderMatch, error: unknown) {
    const failure = { match, error }
    this.failures.push(failure)
    return () => {
      this.failures = this.failures.filter((entry) => entry !== failure)
    }
  }

  /** Counts matching reads in flight, and the most at once. */
  track(match: ReaderMatch): Readonly<Tracker> {
    const tracker = { running: 0, maximum: 0 }
    this.trackers.push({ match, tracker })
    return tracker
  }

  /** Recorded calls of one method. */
  callsOf(method: keyof HistoryReader) {
    return this.calls.filter((call) => call.method === method)
  }

  control(sessionId: string) {
    return this.serve('control', [sessionId], (): SessionControl => {
      const latest = this.turnsOf(sessionId).at(-1) ?? null
      return {
        epoch: this.epoch,
        sequence: this.sequence,
        sessionId,
        summary: sessionSummary(sessionId, { latestTurnStatus: latest?.status ?? null }),
        latestTurn: latest && this.current(latest),
        runtimePresent: latest?.status === 'working' || latest?.status === 'stopping',
        pendingRequests: [],
        ...this.controls.get(sessionId)
      }
    })
  }

  turns(sessionId: string, window: HistoryWindow) {
    // Like the host: three Turns per window, one Turn per step older or newer.
    return this.serve('turns', [sessionId, window], () =>
      this.page(
        sessionId,
        null,
        null,
        this.turnsOf(sessionId),
        window,
        window.kind === 'before' || window.kind === 'after' ? 1 : 3
      )
    )
  }

  items(sessionId: string, turnId: string, collection: HistoryItemCollection, window: HistoryWindow) {
    return this.serve('items', [sessionId, turnId, collection, window], () => {
      this.turnOf(sessionId, turnId)
      // A subagent's own Items are read by the child, as the host reads them.
      const items = (this.history.items.get(turnId) ?? []).filter(
        (item) =>
          !item.childItemId && (collection === 'all' || item.kind === (collection === 'notices' ? 'notice' : 'plan'))
      )
      return this.page(sessionId, turnId, null, items, window, 100)
    })
  }

  subagents(sessionId: string, window: HistoryWindow) {
    return this.serve('subagents', [sessionId, window], () => {
      this.turnsOf(sessionId)
      const children = [...this.history.items.values()]
        .flat()
        .filter((item) => item.sessionId === sessionId && item.kind === 'subagent')
        .sort((a, b) => a.position - b.position)
      return this.page(sessionId, sessionId, null, children, window, 100)
    })
  }

  subagentActivity(sessionId: string, childItemId: string, window: HistoryWindow) {
    return this.serve('subagentActivity', [sessionId, childItemId, window], () => {
      this.item(childItemId)
      const activity = [...this.history.items.values()]
        .flat()
        .filter((item) => item.sessionId === sessionId && item.childItemId === childItemId)
        .sort((a, b) => a.position - b.position)
      return this.page(sessionId, childItemId, null, activity, window, 100)
    })
  }

  requests(sessionId: string, turnId: string, window: HistoryWindow) {
    return this.serve('requests', [sessionId, turnId, window], () => {
      this.turnOf(sessionId, turnId)
      return this.page(sessionId, turnId, null, this.history.requests.get(turnId) ?? [], window, 100)
    })
  }

  questions(sessionId: string, requestId: string, window: HistoryWindow) {
    return this.serve('questions', [sessionId, requestId, window], () => {
      this.turnsOf(sessionId)
      const questions = this.history.questions.get(requestId)
      if (!questions) throw readError('entityNotFound', 'Question request not found', sessionId, requestId)
      return this.page(sessionId, requestId, null, questions, window, 100)
    })
  }

  selections(sessionId: string, requestId: string, questionId: string, window: HistoryWindow) {
    return this.serve('selections', [sessionId, requestId, questionId, window], () => {
      this.turnsOf(sessionId)
      const selections = this.history.selections.get(`${requestId}/${questionId}`)
      if (!selections) throw readError('entityNotFound', 'Question not found', sessionId, questionId)
      return this.page(sessionId, questionId, null, selections, window, 100)
    })
  }

  changes(sessionId: string, itemId: string, window: HistoryWindow) {
    return this.serve('changes', [sessionId, itemId, window], () => {
      this.turnsOf(sessionId)
      const changes = this.history.changes.get(itemId)
      if (!changes) throw readError('entityNotFound', 'Item has no work', sessionId, itemId)
      return this.page(sessionId, itemId, this.fileRevisions.get(itemId) ?? null, changes, window, 100)
    })
  }

  text(sessionId: string, textRef: HistoryTextRef, window: HistoryTextWindow) {
    return this.serve('text', [sessionId, textRef, window], () => this.chunk(sessionId, textRef, window))
  }

  /**
   * Like the host, a read is answered when it arrives: a held read's answer is
   * computed then and delivered when the test releases it.
   */
  private async serve<T>(method: keyof HistoryReader, args: unknown[], answer: () => T): Promise<T> {
    const call = { method, args }
    this.calls.push(call)
    const held = this.holds.filter((entry) => !entry.released && matches(entry.match, call))
    const failure = this.failures.find((entry) => matches(entry.match, call))
    const trackers = this.trackers.filter((entry) => matches(entry.match, call)).map((entry) => entry.tracker)
    for (const tracker of trackers) tracker.maximum = Math.max(tracker.maximum, ++tracker.running)
    try {
      await null
      let result: { value: T } | { error: unknown }
      try {
        result = failure ? { error: failure.error } : { value: answer() }
      } catch (error) {
        result = { error }
      }
      for (const entry of held) await entry.gate.promise
      if ('error' in result) throw result.error
      return result.value
    } finally {
      for (const tracker of trackers) tracker.running--
    }
  }

  private turnsOf(sessionId: string) {
    const turns = this.history.turns.get(sessionId)
    if (!turns) throw readError('sessionNotFound', 'Session not found', sessionId)
    return turns
  }

  private turnOf(sessionId: string, turnId: string) {
    const turn = this.turnsOf(sessionId).find((entry) => entry.id === turnId)
    if (!turn) throw readError('entityNotFound', 'Turn not found', sessionId, turnId)
    return turn
  }

  /** `entry` with every text value whose body the reader stores at that body's current value. */
  private current<T>(entry: T): T {
    if (Array.isArray(entry)) return entry.map((value) => this.current(value)) as T
    if (!entry || typeof entry !== 'object') return entry
    const ref = (entry as { textRef?: HistoryTextRef }).textRef
    if (ref && this.bodies.has(ref.id)) return this.value(ref.id) as T
    return Object.fromEntries(Object.entries(entry).map(([key, value]) => [key, this.current(value)])) as T
  }

  private page<T extends { id: string; position: number }>(
    sessionId: string,
    parentId: string | null,
    collectionRevision: string | null,
    entries: T[],
    window: HistoryWindow,
    size: number
  ): HistoryPage<T> {
    const page = historyPage(
      { epoch: this.epoch, sequence: this.sequence, sessionId, parentId, collectionRevision },
      entries,
      window,
      size
    )
    return { ...page, entries: this.current(page.entries) }
  }

  /** Up to 64 KiB of a body by UTF-8 byte range, from its head, tail, a byte offset or a cursor. */
  private chunk(sessionId: string, textRef: HistoryTextRef, window: HistoryTextWindow): HistoryTextChunk {
    const body = this.bodies.get(textRef.id)
    if (!body) throw readError('entityNotFound', 'Text not found', sessionId, textRef.id)
    if (body.revision !== textRef.revision) throw readError('staleContent', 'Text changed', sessionId, textRef.id)
    const data = (body.bytes ??= encoder.encode(body.text))
    const offset = (value: string) => {
      if (!/^(0|[1-9]\d*)$/.test(value) || Number(value) > data.length)
        throw readError('invalidCursor', 'Invalid text offset', sessionId, textRef.id)
      return Number(value)
    }
    let start = 0
    let end = data.length
    if (window.kind === 'around' || window.kind === 'livePrefix') start = offset(window.byteOffset)
    else if (window.kind === 'after') start = offset(window.cursor)
    else if (window.kind === 'before') end = offset(window.cursor)
    if (window.kind === 'tail' || window.kind === 'before') start = Math.max(0, end - TEXT_CHUNK_BYTES)
    while (start > 0 && start < data.length && (data[start] & 0xc0) === 0x80) start--
    if (window.kind !== 'tail' && window.kind !== 'before') end = Math.min(end, start + TEXT_CHUNK_BYTES)
    while (end > start && end < data.length && (data[end] & 0xc0) === 0x80) end--
    if (end - start > TEXT_CHUNK_BYTES) {
      start = end - TEXT_CHUNK_BYTES
      while (start < end && (data[start] & 0xc0) === 0x80) start++
    }
    return {
      epoch: this.epoch,
      sequence: this.sequence,
      sessionId,
      textRef,
      startByte: String(start),
      endByte: String(end),
      totalBytes: String(data.length),
      text: decoder.decode(data.subarray(start, end)),
      beforeCursor: start > 0 ? String(start) : null,
      afterCursor: end < data.length ? String(end) : null,
      hasEarlier: start > 0,
      hasLater: end < data.length
    }
  }
}
