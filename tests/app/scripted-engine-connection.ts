import { registerHooks } from 'node:module'
import { setImmediate } from 'node:timers/promises'
import type {
  ArchivedSessionQuery,
  ApprovalRequest,
  Command,
  CommandReceipt,
  ConnectionEvent,
  EngineUpdate,
  HistoryFileChange,
  HistoryItem,
  HistoryItemCollection,
  HistoryPage,
  HistoryQuestionAnswer,
  HistoryReadError,
  HistoryRequest,
  HistoryTextChunk,
  HistoryTextRef,
  HistoryTextValue,
  HistoryTextWindow,
  HistoryWindow,
  MessageAttachment,
  MessageAttachmentInput,
  ModelSelection,
  ProviderCheck,
  SessionControl,
  SessionSummary,
  Snapshot,
  TurnOverview,
  TurnStatus
} from '../../apps/desktop/src/generated/contracts.ts'

// The real app source over a scripted engine: only the Tauri transport is replaced.
// `importRealSource` loads app modules with `@tauri-apps/api/core` and
// `@tauri-apps/api/event` resolved to stubs that forward to the connected transport,
// and `connectTransport` chooses that transport. `ScriptedEngine` is a small engine
// a test can script: a snapshot and its update stream, dispatch receipts, and the
// bounded Session and history reads, each of which can be held or failed per call.

const slot = 'scriptedEngineTransport'
const sourceRoot = new URL('../../apps/desktop/src/', import.meta.url)
const stub = (code: string) => `data:text/javascript,${encodeURIComponent(code)}`
const transport = `const transport = () => {
  const connected = globalThis.${slot}
  if (!connected) throw new Error('No scripted engine is connected')
  return connected
}`
const core = stub(`${transport}
export class Channel {
  constructor(callback) { transport().channel = callback }
}
export function invoke(name, args) { return transport().invoke(name, args) }
export function convertFileSrc(filePath, protocol = 'asset') {
  return protocol + '://localhost/' + encodeURIComponent(filePath)
}
`)
const event = stub(`${transport}
export async function listen(name, handler) {
  const connected = transport()
  return connected.listen ? connected.listen(name, handler) : () => {}
}
`)

/** The arguments of a Tauri command, named as the app passes them. */
export type CallArgs = {
  command?: Command
  sessionId?: string
  turnId?: string
  requestId?: string
  itemId?: string
  collection?: HistoryItemCollection
  list?: boolean
  window?: HistoryWindow
  input?: MessageAttachmentInput
  [name: string]: unknown
}

/** What the stubbed Tauri modules forward to. */
export type EngineTransport = {
  channel?: (message: ConnectionEvent) => void
  invoke(name: string, args: CallArgs): Promise<unknown>
  listen?(name: string, handler: (event: { payload: unknown }) => void): () => void
}

/** Loads app modules with the Tauri transport replaced; returns what `load` imports. */
export async function importRealSource<T>(load: () => Promise<T>): Promise<T> {
  const hooks = registerHooks({
    resolve(specifier, context, nextResolve) {
      if (specifier === '@tauri-apps/api/core') return { url: core, shortCircuit: true }
      if (specifier === '@tauri-apps/api/event') return { url: event, shortCircuit: true }
      if (specifier.startsWith('@/')) return nextResolve(new URL(`${specifier.slice(2)}.ts`, sourceRoot).href, context)
      if (
        context.parentURL?.startsWith(sourceRoot.href) &&
        /^\.\.?\//.test(specifier) &&
        !/\.(?:[cm]?[jt]sx?|json)$/.test(specifier)
      )
        return nextResolve(`${specifier}.ts`, context)
      return nextResolve(specifier, context)
    }
  })
  try {
    return await load()
  } finally {
    hooks.deregister()
  }
}

/** Routes the app's Tauri calls to `next` until `disconnectTransport`. */
export function connectTransport(next: EngineTransport) {
  ;(globalThis as Record<string, unknown>)[slot] = next
}

export function disconnectTransport() {
  delete (globalThis as Record<string, unknown>)[slot]
}

let app: ReturnType<typeof importApp> | undefined
const importApp = () =>
  importRealSource(async () => ({
    ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
    ...(await import('../../apps/desktop/src/app/session-controller.ts'))
  }))

/** Lets pending transport replies and their follow-up reads settle. */
export async function settle() {
  for (let i = 0; i < 20; i++) await setImmediate()
}

/**
 * The real session source and controller connected to `engine`, after its
 * snapshot arrived. `close` closes the controller and disconnects the engine.
 */
export async function openRealController(engine: EngineTransport) {
  const { createRealSessionSource, SessionController } = await (app ??= importApp())
  connectTransport(engine)
  const source = createRealSessionSource()
  const controller = new SessionController(source, { chooseWorkspace: async () => null })
  await settle()
  return {
    source,
    controller,
    close() {
      controller.close()
      disconnectTransport()
    }
  }
}

/** A promise a test releases. */
export type Gate = { promise: Promise<void>; release: () => void }
export function gate(): Gate {
  let release = () => {}
  const promise = new Promise<void>((resolve) => (release = resolve))
  return { promise, release }
}

/** One Tauri call the app made. */
export type EngineCall = { name: string; args: CallArgs }
/** A Tauri command name, or a test of the call. */
export type CallMatch = string | ((call: EngineCall) => boolean)
const matches = (match: CallMatch, call: EngineCall) => (typeof match === 'string' ? call.name === match : match(call))

const selection: ModelSelection = { provider: 'Codex', model: 'model-a', effort: 'high' }

/** A complete text value; complete values need no text reads. */
export function textValue(id: string, preview = id): HistoryTextValue {
  return { preview, complete: true, byteLength: String(preview.length), textRef: { id, revision: 'r1' } }
}

export function historyItem(
  sessionId: string,
  turnId: string,
  id: string,
  position: number,
  patch: Partial<HistoryItem> = {}
): HistoryItem {
  return {
    id,
    sessionId,
    turnId,
    position,
    kind: 'assistantMessage',
    completed: true,
    createdAtMs: position,
    text: textValue(`${id}:text`),
    work: null,
    ...patch
  }
}

/** A work Item with `changeCount` changed files. */
export function workItem(sessionId: string, turnId: string, id: string, position: number, changeCount = 0) {
  return historyItem(sessionId, turnId, id, position, {
    kind: 'fileChange',
    work: {
      title: textValue(`${id}:title`),
      status: 'succeeded',
      output: textValue(`${id}:output`),
      outputDroppedBytes: 0,
      changeCount
    }
  })
}

export function turnOverview(
  sessionId: string,
  id: string,
  position: number,
  status: TurnStatus = 'completed',
  patch: Partial<TurnOverview> = {}
): TurnOverview {
  return {
    id,
    sessionId,
    position,
    status,
    startedAtMs: position,
    settledAtMs: status === 'working' || status === 'stopping' ? null : position,
    modelProvider: textValue(`${id}:provider`, 'Codex'),
    modelId: textValue(`${id}:model`, selection.model),
    modelEffort: null,
    runtimeMode: textValue(`${id}:mode`, 'Default'),
    error: null,
    origin: 'user',
    userMessage: historyItem(sessionId, id, `${id}-user`, 0, { kind: 'userMessage' }),
    finalAssistantMessage: null,
    itemCount: 1,
    requestCount: 0,
    noticeCount: 0,
    planCount: 0,
    hasUnfinishedContent: false,
    hasUnfinishedMessageContent: false,
    ...patch
  }
}

export function sessionSummary(id: string, patch: Partial<SessionSummary> = {}): SessionSummary {
  return {
    id,
    title: id,
    workspace: '/workspace',
    projectId: null,
    pinned: false,
    unread: false,
    provider: 'Codex',
    providerInstance: 'default',
    providerConversationReference: `native-${id}`,
    createdAtMs: 1,
    lastActivityAtMs: 1,
    continuationUnavailableReason: null,
    latestTurnStatus: 'completed',
    latestTurnPreview: null,
    latestModelSelection: selection,
    nextWorkModes: null,
    pendingRequests: 0,
    pendingQuestions: 0,
    queue: { entries: [], paused: false, pauseReason: null },
    ...patch
  }
}

export function providerCheck(providerInstance = 'default', provider = 'Codex', patch: Partial<ProviderCheck> = {}) {
  const check: ProviderCheck = {
    providerInstance,
    provider,
    checkRequired: false,
    checking: false,
    error: null,
    workModeCatalog: null,
    capabilities: {
      continuation: true,
      interrupt: true,
      approvals: true,
      steering: true,
      questions: false,
      rollback: false,
      fork: false,
      attachments: true
    },
    availability: {
      executable: provider.toLowerCase(),
      version: '1',
      compatibility: { status: 'supported' },
      models: [{ id: selection.model, label: 'A', efforts: ['high'], defaultEffort: 'high', isDefault: true }]
    },
    lastSuccessfulCatalog: null,
    ...patch
  }
  return check
}

/** A typed read error, as the host reports it. */
export function readError(
  code: HistoryReadError['code'],
  message: string,
  sessionId: string,
  entityId: string | null = null
): HistoryReadError {
  return { code, message, sessionId, entityId }
}

/** The header fields of a history page: who answers it and for which parent collection. */
export type HistoryPageHeader = Pick<
  HistoryPage<unknown>,
  'epoch' | 'sequence' | 'sessionId' | 'parentId' | 'collectionRevision'
>

/** The list chooses running children first. Direct lookups see the entire Session. */
export function subagentEntries(items: Map<string, HistoryItem[]>, sessionId: string, list: boolean) {
  const children = [...items.values()].flat().filter((item) => item.sessionId === sessionId && item.kind === 'subagent')
  return list
    ? children.sort((a, b) => Number(a.completed) - Number(b.completed) || b.position - a.position).slice(0, 500)
    : children
}

/** A bounded page of up to `size` of `entries` (ordered by position), as the host pages them. */
export function historyPage<T extends { id: string; position: number }>(
  header: HistoryPageHeader,
  entries: T[],
  window: HistoryWindow,
  size: number
): HistoryPage<T> {
  const sorted = entries.toSorted((a, b) => a.position - b.position)
  const count = sorted.length
  let start = 0
  let end = Math.min(size, count)
  if (window.kind === 'latest') {
    end = count
    start = Math.max(0, count - size)
  } else if (window.kind === 'before') {
    const cursor = Number(window.cursor)
    end = sorted.filter((entry) => entry.position < cursor).length
    start = Math.max(0, end - size)
  } else if (window.kind === 'after') {
    const cursor = Number(window.cursor)
    start = sorted.filter((entry) => entry.position <= cursor).length
    end = Math.min(count, start + size)
  } else if (window.kind === 'atTurn') {
    start = sorted.findIndex((entry) => entry.position === window.position)
    if (start < 0) start = count
    end = Math.min(count, start + 1)
  } else if (window.kind === 'around') {
    const index = sorted.findIndex((entry) => entry.id === window.anchorId)
    if (index < 0) throw readError('entityNotFound', 'History entry not found', header.sessionId, window.anchorId)
    start = Math.max(0, Math.min(index - Math.floor((size - 1) / 2), count - size))
    end = Math.min(count, start + size)
  }
  const slice = sorted.slice(start, end)
  return {
    ...header,
    entries: slice,
    beforeCursor: slice.length ? String(slice[0].position) : null,
    afterCursor: slice.length ? String(slice.at(-1).position) : null,
    hasOlder: start > 0,
    hasNewer: end < count
  }
}

type Tracker = { running: number; maximum: number }

/**
 * A scriptable engine over the stubbed transport. Its history is plain data a test
 * edits: Sessions in `snapshot`, their Turns, Items, Requests and file changes.
 * Every call is recorded in `calls`; `hold` and `fail` script individual calls.
 *
 * Like the engine, it answers when it receives a call: a held call's answer is
 * computed then and arrives when the test releases it. Dispatch accepts every
 * command unless `decide` refuses it, and applies a few commands to its history:
 * `sendMessage` starts a working Turn, `interrupt` marks the Turn stopping,
 * `deleteSession` removes the Session, and `archiveSession` and `restoreSession`
 * move it out of and back into the active list, each published as an update.
 */
export class ScriptedEngine implements EngineTransport {
  channel?: (message: ConnectionEvent) => void
  snapshot: Snapshot
  /** Every Tauri call, in order. */
  readonly calls: EngineCall[] = []
  /** Every command the host received, including refused ones. */
  readonly dispatched: Command[] = []
  /** Turns of each Session, by Session id. */
  readonly turns = new Map<string, TurnOverview[]>()
  /** Items of each Turn, by Turn id. */
  readonly items = new Map<string, HistoryItem[]>()
  /** Historical Requests of each Turn, by Turn id. */
  readonly requests = new Map<string, HistoryRequest[]>()
  /** Questions of each Request, by Request id. */
  readonly questions = new Map<string, HistoryQuestionAnswer[]>()
  /** Changed files of each work Item, by Item id. */
  readonly changes = new Map<string, HistoryFileChange[]>()
  /** Full bodies of incomplete text values, by text id. */
  readonly texts = new Map<string, string>()
  /** Fields a Session's control read reports beyond its summary and latest Turn. */
  readonly controls = new Map<
    string,
    Partial<Pick<SessionControl, 'restartContinuation' | 'runtimePresent' | 'pendingRequests' | 'checkout'>>
  >()
  /** Archived Sessions, newest archived last; their history stays readable. */
  readonly archived = new Map<string, SessionSummary>()
  /** Refuses a command with the returned error, or adjusts its receipt. */
  decide: (command: Command) => string | Partial<CommandReceipt> | undefined = () => undefined
  /** Answers for other Tauri commands, by name. */
  readonly handlers = new Map<string, (args: CallArgs) => unknown>()
  private holds: { match: CallMatch; gate: Gate; released: boolean }[] = []
  private failures: { match: CallMatch; error: unknown }[] = []
  private trackers: { match: CallMatch; tracker: Tracker }[] = []
  private turnCount = 0

  constructor(snapshot: Partial<Snapshot> = {}) {
    this.snapshot = {
      epoch: 'epoch-1',
      sequence: 1,
      commandCatalogs: [],
      projects: [],
      sessions: [],
      storage: null,
      runtimeRecoveryError: null,
      runtimeCleaning: false,
      providerUpdates: { checksEnabled: true, entries: [], manualCommands: [] },
      providerProfiles: [],
      removedProviders: [],
      restartContinuations: [],
      draft: {
        workModeRevision: 'r1',
        workModes: null,
        providerInstance: 'default',
        projectId: null,
        workspace: '/workspace',
        provider: 'Codex',
        checking: false,
        availability: null,
        selection,
        error: null,
        runtimeMode: 'Default'
      },
      providerChecks: [providerCheck()],
      usageLimits: [],
      ...snapshot
    }
  }

  /** Adds a saved Session with `turns` Turns, oldest first; the latest has `status`. */
  addSession(
    id: string,
    { turns = 1, status = 'completed' as TurnStatus, summary = {} as Partial<SessionSummary> } = {}
  ) {
    const row = sessionSummary(id, { latestTurnStatus: status, ...summary })
    this.snapshot = { ...this.snapshot, sessions: [...this.snapshot.sessions, row] }
    this.turns.set(
      id,
      Array.from({ length: turns }, (_, index) =>
        turnOverview(id, `${id}-t${index + 1}`, index + 1, index + 1 === turns ? status : 'completed')
      )
    )
    return row
  }

  latestTurn(sessionId: string) {
    const turn = this.turns.get(sessionId)?.at(-1)
    return turn ? this.counted(turn) : null
  }

  /** Like the host: a Turn counts the subagents it launched, and says nothing for none. */
  private counted(turn: TurnOverview): TurnOverview {
    const launchCount = (this.items.get(turn.id) ?? []).filter(
      (item) => item.kind === 'subagent' && !item.childItemId
    ).length
    return launchCount ? { ...turn, launchCount } : turn
  }

  /** Publishes an update as the next event of the stream. */
  emit(update: EngineUpdate) {
    this.snapshot = { ...this.snapshot, sequence: this.snapshot.sequence + 1 }
    this.channel?.({ kind: 'update', event: { sequence: this.snapshot.sequence, update } })
  }

  /** Replaces a Turn, or appends a new one, and publishes it. */
  changeTurn(turn: TurnOverview) {
    const turns = (this.turns.get(turn.sessionId) ?? []).filter((entry) => entry.id !== turn.id)
    this.turns.set(
      turn.sessionId,
      [...turns, turn].sort((a, b) => a.position - b.position)
    )
    this.emit({ kind: 'turnChanged', sessionId: turn.sessionId, turn: this.counted(turn) })
  }

  /** A stream gap: the connection reconnects and reads the current snapshot. */
  resync() {
    this.channel?.({ kind: 'resyncRequired' })
  }

  /** Holds matching calls made from now until released; their answers arrive on release. */
  hold(match: CallMatch) {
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

  /** Fails matching calls with `error` until the returned stop is called. */
  fail(match: CallMatch, error: unknown) {
    const failure = { match, error }
    this.failures.push(failure)
    return () => {
      this.failures = this.failures.filter((entry) => entry !== failure)
    }
  }

  /** Counts matching calls in flight, and the most at once. */
  track(match: CallMatch): Readonly<Tracker> {
    const tracker = { running: 0, maximum: 0 }
    this.trackers.push({ match, tracker })
    return tracker
  }

  /** Recorded calls of one command name. */
  callsOf(name: string) {
    return this.calls.filter((call) => call.name === name)
  }

  async invoke(name: string, args: CallArgs) {
    const call = { name, args }
    this.calls.push(call)
    if (name === 'dispatch') this.dispatched.push(args.command)
    const held = this.holds.filter((entry) => !entry.released && matches(entry.match, call))
    const failure = this.failures.find((entry) => matches(entry.match, call))
    const trackers = this.trackers.filter((entry) => matches(entry.match, call)).map((entry) => entry.tracker)
    for (const tracker of trackers) tracker.maximum = Math.max(tracker.maximum, ++tracker.running)
    try {
      // The host handles a call after the transport delivers it.
      await null
      let answer: { value: unknown } | { error: unknown }
      try {
        answer = failure ? { error: failure.error } : { value: this.answer(name, args) }
      } catch (error) {
        answer = { error }
      }
      for (const entry of held) await entry.gate.promise
      if ('error' in answer) throw answer.error
      return answer.value
    } finally {
      for (const tracker of trackers) tracker.running--
    }
  }

  private answer(name: string, args: CallArgs): unknown {
    const handler = this.handlers.get(name)
    if (handler) return handler(args)
    switch (name) {
      case 'connect':
        return this.snapshot
      case 'dispatch':
        return this.receive(args.command)
      case 'read_session_control':
        return this.control(args.sessionId)
      case 'read_session_history':
        // Like the host: three Turns per window, one Turn per step older or newer.
        return this.page(
          args.sessionId,
          null,
          this.history(args.sessionId),
          args.window,
          args.window.kind === 'before' || args.window.kind === 'after' ? 1 : 3
        )
      case 'read_turn_items': {
        // A subagent's own Items are read by the child, as the host reads them (GEN-308).
        const items = (this.items.get(args.turnId) ?? []).filter(
          (item) =>
            !item.childItemId &&
            (args.collection === 'all' ||
              item.kind ===
                ({ notices: 'notice', plans: 'plan', launches: 'subagent' } as const)[
                  args.collection as 'notices' | 'plans' | 'launches'
                ])
        )
        return this.page(args.sessionId, args.turnId, items, args.window, 100)
      }
      case 'read_session_subagents': {
        const entries = subagentEntries(this.items, args.sessionId, !!args.list)
        return this.page(args.sessionId, args.sessionId, entries, args.window, 100)
      }
      case 'read_subagent_activity': {
        const activity = [...this.items.values()]
          .flat()
          .filter((item) => item.sessionId === args.sessionId && item.childItemId === args.childItemId)
        return this.page(args.sessionId, args.childItemId as string, activity, args.window, 100)
      }
      case 'read_turn_requests':
        return this.page(args.sessionId, args.turnId, this.requests.get(args.turnId) ?? [], args.window, 100)
      case 'read_request_questions':
        return this.page(args.sessionId, args.requestId, this.questions.get(args.requestId) ?? [], args.window, 100)
      case 'read_item_changes':
        return this.page(args.sessionId, args.itemId, this.changes.get(args.itemId) ?? [], args.window, 100)
      case 'read_history_text':
        return this.text(args.sessionId, args.textRef as HistoryTextRef, args.window as HistoryTextWindow)
      case 'prepare_message_attachment': {
        if (args.input.kind === 'savedMessage') {
          const { itemId, attachmentId } = args.input
          const item = [...this.items.values()]
            .flat()
            .find((item) => item.id === itemId && item.sessionId === args.draftSessionId)
          const saved = item?.attachments?.find((file) => file.id === attachmentId)
          if (!saved) throw new Error('Missing saved attachment')
          return { ...saved, id: `retry-${attachmentId}` }
        }
        const fileName: string =
          args.input.kind === 'selectedPath' ? args.input.path.split('/').at(-1) : args.input.name
        const attachment: MessageAttachment = {
          id: `host-${fileName}`,
          name: fileName,
          kind: 'text',
          mimeType: 'text/plain',
          sizeBytes: 5
        }
        return attachment
      }
      case 'remove_draft_attachment':
        return null
      case 'read_archived_sessions': {
        // Newest archived first; the cursor is the count of rows already read.
        const rows = [...this.archived.values()].reverse()
        const query = args.query as ArchivedSessionQuery
        const start = query.cursor ? Number(query.cursor) : 0
        const end = start + (query.limit || 50)
        return {
          sessions: rows.slice(start, end).map((session) => ({
            sessionId: session.id,
            providerConversationReference: session.providerConversationReference,
            title: session.title,
            projectId: session.projectId ?? null,
            projectName: this.snapshot.projects.find((project) => project.id === session.projectId)?.name ?? null,
            workspace: session.workspace,
            archivedAtMs: session.archive!.archivedAtMs,
            reason: session.archive!.reason
          })),
          nextCursor: end < rows.length ? String(end) : null
        }
      }
      default:
        throw new Error(`Unexpected ${name}`)
    }
  }

  private receive(command: Command): CommandReceipt {
    const receipt: CommandReceipt = {
      commandId: command.commandId,
      accepted: true,
      sessionId: 'sessionId' in command ? command.sessionId : null,
      turnId: null,
      projectId: null,
      error: null
    }
    const decision = this.decide(command)
    if (typeof decision === 'string') return { ...receipt, accepted: false, error: decision }
    // A refusal shaped by the test, such as one with a typed blocker, changes nothing either.
    if (decision?.accepted === false) return { ...receipt, ...decision }
    if (command.kind === 'sendMessage') {
      const latest = this.latestTurn(command.sessionId)
      const turn = turnOverview(
        command.sessionId,
        `${command.sessionId}-sent-${++this.turnCount}`,
        (latest?.position ?? 0) + 1,
        'working'
      )
      this.changeTurn(turn)
      receipt.turnId = turn.id
    } else if (command.kind === 'interrupt') {
      const turn = this.turns.get(command.sessionId)?.find((entry) => entry.id === command.turnId)
      if (turn?.status === 'working') this.changeTurn({ ...turn, status: 'stopping' })
    } else if (command.kind === 'deleteSession') {
      this.snapshot = {
        ...this.snapshot,
        sessions: this.snapshot.sessions.filter((session) => session.id !== command.sessionId)
      }
      this.turns.delete(command.sessionId)
      this.emit({ kind: 'sessionRemoved', sessionId: command.sessionId })
    } else if (command.kind === 'archiveSession') {
      const row = this.snapshot.sessions.find((session) => session.id === command.sessionId)
      if (row) {
        const archivedAtMs = Math.max(
          Date.now(),
          ...[...this.archived.values()].map((s) => s.archive!.archivedAtMs + 1)
        )
        this.archived.set(row.id, { ...row, archive: { archivedAtMs, reason: 'manual' } })
        this.snapshot = { ...this.snapshot, sessions: this.snapshot.sessions.filter((session) => session !== row) }
        this.emit({ kind: 'sessionArchived', sessionId: row.id })
      }
    } else if (command.kind === 'restoreSession') {
      const archived = this.archived.get(command.sessionId)
      if (archived) {
        this.archived.delete(command.sessionId)
        const row: SessionSummary = { ...archived }
        delete row.archive
        this.snapshot = { ...this.snapshot, sessions: [row, ...this.snapshot.sessions] }
        this.emit({ kind: 'sessionChanged', session: row })
      }
    }
    return { ...receipt, ...decision }
  }

  private history(sessionId: string) {
    const turns = this.turns.get(sessionId)
    if (!turns || !(this.snapshot.sessions.some((session) => session.id === sessionId) || this.archived.has(sessionId)))
      throw readError('sessionNotFound', 'Session not found', sessionId)
    return turns.map((turn) => this.counted(turn))
  }

  /** The Session's current controls: its summary, latest Turn and scripted fields. */
  control(sessionId: string): SessionControl {
    const summary = this.snapshot.sessions.find((session) => session.id === sessionId) ?? this.archived.get(sessionId)
    if (!summary) throw readError('sessionNotFound', 'Session not found', sessionId)
    const pendingRequests: ApprovalRequest[] = []
    return {
      epoch: this.snapshot.epoch,
      sequence: this.snapshot.sequence,
      sessionId,
      summary,
      latestTurn: this.latestTurn(sessionId),
      runtimePresent: false,
      pendingRequests,
      ...this.controls.get(sessionId)
    }
  }

  /** A chunk of up to 64 KiB of a text body, read from its head, tail or a byte offset. */
  private text(sessionId: string, textRef: HistoryTextRef, window: HistoryTextWindow): HistoryTextChunk {
    const body = this.texts.get(textRef.id)
    if (body === undefined) throw readError('entityNotFound', 'Text not found', sessionId, textRef.id)
    const chunk = 64 * 1024
    const start =
      window.kind === 'around'
        ? Number(window.byteOffset)
        : window.kind === 'tail'
          ? Math.max(0, body.length - chunk)
          : window.kind === 'after'
            ? Number(window.cursor)
            : window.kind === 'before'
              ? Math.max(0, Number(window.cursor) - chunk)
              : 0
    const end = Math.min(body.length, start + chunk)
    return {
      epoch: this.snapshot.epoch,
      sequence: this.snapshot.sequence,
      sessionId,
      textRef,
      startByte: String(start),
      endByte: String(end),
      totalBytes: String(body.length),
      text: body.slice(start, end),
      beforeCursor: start > 0 ? String(start) : null,
      afterCursor: end < body.length ? String(end) : null,
      hasEarlier: start > 0,
      hasLater: end < body.length
    }
  }

  private page<T extends { id: string; position: number }>(
    sessionId: string,
    parentId: string | null,
    entries: T[],
    window: HistoryWindow,
    size: number
  ): HistoryPage<T> {
    const { epoch, sequence } = this.snapshot
    return historyPage({ epoch, sequence, sessionId, parentId, collectionRevision: null }, entries, window, size)
  }
}
