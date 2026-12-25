import { ConcurrencyLimit } from '../lib/concurrency-limit.ts'
import type {
  BackgroundTask,
  BackgroundTaskOutput,
  BackgroundTasksSnapshot,
  Command,
  CommandReceipt,
  EngineEvent,
  Snapshot
} from '../generated/contracts'
import type {
  BackgroundActivity,
  BackgroundSessions,
  BackgroundTaskOutputState,
  BackgroundTasksSource,
  BackgroundTasksState
} from '../app-source/background-tasks-source'

type TaskLookup = { itemId: string } | { taskId: string }
type VersionedTask = { task: BackgroundTask; sequence: number }
type SessionTasks = {
  headers: Map<string, VersionedTask>
  state: BackgroundTasksState
  reads: Map<string, Promise<void>>
  queued?: boolean
}
type OutputWatch = {
  sessionId: string
  taskId: string
  count: number
  state: BackgroundTaskOutputState
  pending?: { next?: 'revision' | 'final' }
  timer?: ReturnType<typeof setTimeout>
}

const rosterKey = JSON.stringify(null)
const emptySession: BackgroundTasksState = { tasks: [], loading: false }
const emptyOutput: BackgroundTaskOutputState = { tail: '', revision: '', droppedBytes: '0', loading: false }
const rosterConcurrency = 4
const refreshMs = 1000
const errorMessage = (error: unknown) =>
  error instanceof Error
    ? error.message
    : typeof error === 'object' && error && 'message' in error
      ? String(error.message)
      : String(error)
const outputKey = (sessionId: string, taskId: string) => JSON.stringify([sessionId, taskId])

export class RealBackgroundTasks implements BackgroundTasksSource {
  private listeners = new Set<() => void>()
  private sessions = new Map<string, SessionTasks>()
  private outputs = new Map<string, OutputWatch>()
  private liveSessions = new Set<string>()
  private activeSessions = new Map<string, BackgroundActivity>()
  private readonly selected = new Map<symbol, string>()
  // Reconnecting may reveal many live Sessions at once. Bound speculative header reads,
  // leaving direct item and task requests independent of that backlog.
  private rosterReads = new ConcurrencyLimit(rosterConcurrency)
  private epoch?: string
  private sequence = -1
  private closed = false

  private readonly query: (sessionId: string, lookup?: TaskLookup) => Promise<BackgroundTasksSnapshot>
  private readonly queryOutput: (sessionId: string, taskId: string) => Promise<BackgroundTaskOutput>
  private readonly submit: (command: Command) => Promise<CommandReceipt>

  constructor(
    query: RealBackgroundTasks['query'],
    queryOutput: RealBackgroundTasks['queryOutput'],
    submit: RealBackgroundTasks['submit']
  ) {
    this.query = query
    this.queryOutput = queryOutput
    this.submit = submit
  }

  subscribe = (listener: () => void) => {
    if (this.closed) return () => {}
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  private publish() {
    for (const listener of this.listeners) listener()
  }

  backgroundTaskSessions = (): BackgroundSessions => this.activeSessions
  readSession = (sessionId: string) => this.sessions.get(sessionId)?.state ?? emptySession
  readOutput = (sessionId: string, taskId: string) =>
    this.outputs.get(outputKey(sessionId, taskId))?.state ?? emptyOutput

  watchSession = (sessionId: string) => {
    if (this.closed) return () => {}
    const pane = Symbol()
    this.selected.set(pane, sessionId)
    void this.load(sessionId)
    return () => {
      this.selected.delete(pane)
    }
  }

  ensureForItem = (sessionId: string, itemId: string) => this.load(sessionId, { itemId })
  ensureForTask = (sessionId: string, taskId: string) => this.load(sessionId, { taskId })

  private session(sessionId: string) {
    let session = this.sessions.get(sessionId)
    if (!session) {
      session = { headers: new Map(), state: emptySession, reads: new Map() }
      this.sessions.set(sessionId, session)
    }
    return session
  }

  // Queue only the speculative request. Opening a waiting Session claims its read immediately.
  private queueRoster(sessionId: string) {
    const session = this.session(sessionId)
    if (session.queued || session.reads.has(rosterKey)) return
    session.queued = true
    void this.rosterReads.run(async () => {
      if (!session.queued || this.sessions.get(sessionId) !== session) return
      session.queued = false
      if (this.liveSessions.has(sessionId)) await this.load(sessionId, undefined, false)
    })
  }

  private load(sessionId: string, lookup?: TaskLookup, notifyLoading = true): Promise<void> {
    const epoch = this.epoch
    if (!epoch) return Promise.resolve()
    const session = this.session(sessionId)
    const key = lookup ? JSON.stringify(lookup) : rosterKey
    if (!lookup) session.queued = false
    const existing = session.reads.get(key)
    if (existing) return existing
    const floor = this.sequence
    const current = () => this.epoch === epoch && this.sessions.get(sessionId) === session
    const pending = Promise.resolve()
      .then(() => (current() ? this.query(sessionId, lookup) : undefined))
      .then((result) => {
        if (!result || !current()) return
        if (result.epoch !== epoch || result.sessionId !== sessionId || result.sequence < floor)
          throw new Error('Background task read is out of date. Try again.')
        session.state = { tasks: session.state.tasks, loading: lookup ? session.state.loading : false }
        for (const task of result.tasks) this.merge(sessionId, session, task, result.sequence)
        this.updateTasks(sessionId, session)
      })
      .catch((error: unknown) => {
        if (!current()) return
        session.state = {
          ...session.state,
          loading: lookup ? session.state.loading : false,
          error: errorMessage(error)
        }
        // Retire speculative activity, but let a later header event restore it.
        if (!lookup) this.updateTasks(sessionId, session)
      })
      .finally(() => {
        if (!current()) return
        session.reads.delete(key)
        this.publish()
      })
    session.reads.set(key, pending)
    if (!lookup) {
      session.state = { tasks: session.state.tasks, loading: true }
      if (notifyLoading) this.publish()
    }
    return pending
  }

  private merge(sessionId: string, session: SessionTasks, task: BackgroundTask, sequence: number) {
    const previous = session.headers.get(task.id)
    if (previous && previous.sequence >= sequence) return
    session.headers.set(task.id, { task, sequence })
    const watch = this.outputs.get(outputKey(sessionId, task.id))
    if (!watch?.count) return
    const ended = previous && previous.task.state.kind !== 'ended' && task.state.kind === 'ended'
    if (ended || previous?.task.outputRevision !== task.outputRevision)
      this.refreshOutput(watch, ended ? 'final' : 'revision')
    else this.scheduleOutput(watch)
  }

  private updateTasks(sessionId: string, session: SessionTasks) {
    session.state = {
      ...session.state,
      tasks: [...session.headers.values()]
        .map(({ task }) => task)
        .sort((a, b) => {
          if (a.state.kind !== 'ended') return b.state.kind === 'ended' ? -1 : a.id.localeCompare(b.id)
          if (b.state.kind !== 'ended') return 1
          return b.state.atMs - a.state.atMs || b.id.localeCompare(a.id)
        })
    }
    if (!this.liveSessions.has(sessionId)) return
    const live = session.state.tasks.filter((task) => task.state.kind !== 'ended')
    const hasCommand = live.some((task) => task.kind !== 'agent')
    const hasAgent = live.some((task) => task.kind === 'agent')
    const previous = this.activeSessions.get(sessionId)
    if (!hasAgent && !hasCommand) {
      if (previous) {
        this.activeSessions = new Map(this.activeSessions)
        this.activeSessions.delete(sessionId)
      }
      return
    }
    if (previous?.hasAgent === hasAgent && previous.hasCommand === hasCommand) return
    this.activeSessions = new Map(this.activeSessions).set(sessionId, { hasAgent, hasCommand })
  }

  snapshot(value: Snapshot) {
    if (this.closed || this.epoch === value.epoch) return
    // The connection also publishes summary updates as snapshots. Events own updates within an epoch.
    if (this.epoch !== undefined) this.resync()
    this.epoch = value.epoch
    this.sequence = value.sequence
    // A snapshot only names live Sessions. Read their headers once, including off-screen Sessions.
    // Build the initial activity map once. Incremental events use copy-on-write after publication.
    this.liveSessions = new Set(value.backgroundTaskSessions)
    this.activeSessions = new Map()
    for (const id of this.liveSessions) this.activeSessions.set(id, { hasAgent: true, hasCommand: false })
    this.publish()
    for (const id of new Set(this.selected.values())) void this.load(id)
    for (const id of this.liveSessions) this.queueRoster(id)
    for (const watch of this.outputs.values()) this.startWatching(watch)
  }

  event({ sequence, update }: EngineEvent) {
    if (!this.epoch || sequence <= this.sequence) return
    this.sequence = sequence
    if (update.kind === 'sessionRemoved' || update.kind === 'sessionArchived') {
      this.sessions.delete(update.sessionId)
      for (const [pane, id] of this.selected) if (id === update.sessionId) this.selected.delete(pane)
      for (const [key, watch] of this.outputs) {
        if (watch.sessionId !== update.sessionId) continue
        this.resetOutput(watch)
        this.outputs.delete(key)
      }
      this.setActive(update.sessionId, false)
      this.publish()
    } else if (update.kind === 'sessionControlChanged' && update.hasBackgroundTasks !== undefined) {
      if (this.setActive(update.sessionId, update.hasBackgroundTasks)) this.publish()
    } else if (update.kind === 'backgroundTaskChanged') {
      const session = this.sessions.get(update.sessionId)
      if (!session) return
      this.merge(update.sessionId, session, update.task, sequence)
      this.updateTasks(update.sessionId, session)
      this.publish()
    }
  }

  private setActive(sessionId: string, present: boolean) {
    if (this.liveSessions.has(sessionId) === present && (!present || this.activeSessions.has(sessionId))) return false
    if (present) this.liveSessions.add(sessionId)
    else this.liveSessions.delete(sessionId)
    const next = new Map(this.activeSessions)
    // Keep live work visible until its headers identify the agent or commands.
    if (present) next.set(sessionId, { hasAgent: true, hasCommand: false })
    else next.delete(sessionId)
    this.activeSessions = next
    if (present) {
      const session = this.sessions.get(sessionId)
      if (session?.state.tasks.some((task) => task.state.kind !== 'ended')) this.updateTasks(sessionId, session)
      else this.queueRoster(sessionId)
    }
    return true
  }

  retryOutput = (sessionId: string, taskId: string) => {
    const watch = this.outputs.get(outputKey(sessionId, taskId))
    if (this.epoch && watch?.count && watch.state.error !== undefined) this.refreshOutput(watch)
  }

  watchOutput = (sessionId: string, taskId: string) => {
    if (this.closed) return () => {}
    const key = outputKey(sessionId, taskId)
    const watch = this.outputs.get(key) ?? {
      sessionId,
      taskId,
      count: 0,
      state: emptyOutput
    }
    this.outputs.set(key, watch)
    if (++watch.count === 1) this.startWatching(watch)
    let subscribed = true
    return () => {
      if (!subscribed) return
      subscribed = false
      if (--watch.count !== 0 || this.outputs.get(key) !== watch) return
      this.resetOutput(watch)
      this.outputs.delete(key)
      this.publish()
    }
  }

  private header(watch: OutputWatch) {
    return this.sessions.get(watch.sessionId)?.headers.get(watch.taskId)?.task
  }

  private startWatching(watch: OutputWatch) {
    if (!this.epoch) return
    if (!this.header(watch)) void this.ensureForTask(watch.sessionId, watch.taskId)
    this.refreshOutput(watch)
  }

  private refreshOutput(watch: OutputWatch, reason: 'revision' | 'final' = 'revision') {
    clearTimeout(watch.timer)
    watch.timer = undefined
    if (watch.pending) {
      if (watch.pending.next !== 'final') watch.pending.next = reason
      return
    }
    const token: NonNullable<OutputWatch['pending']> = {}
    watch.pending = token
    const loading = watch.state.revision === ''
    if (watch.state.loading !== loading || watch.state.error !== undefined) {
      watch.state = { ...watch.state, loading, error: undefined }
      this.publish()
    }
    const initialState = watch.state
    void Promise.resolve()
      .then(() => (watch.pending === token ? this.queryOutput(watch.sessionId, watch.taskId) : undefined))
      .then((result) => {
        if (!result || watch.pending !== token) return
        const revision = this.header(watch)?.outputRevision
        if (token.next === 'final' || (token.next === 'revision' && revision !== result.revision)) return
        token.next = undefined
        if (watch.state.revision === result.revision && !watch.state.loading && watch.state.error === undefined) return
        watch.state = {
          ...(watch.state.revision === result.revision ? watch.state : result),
          loading: false,
          error: undefined
        }
      })
      .catch((error: unknown) => {
        if (watch.pending === token) watch.state = { ...watch.state, loading: false, error: errorMessage(error) }
      })
      .finally(() => {
        if (watch.pending !== token) return
        watch.pending = undefined
        if (token.next) this.refreshOutput(watch)
        else this.scheduleOutput(watch)
        if (watch.state !== initialState) this.publish()
      })
  }

  private scheduleOutput(watch: OutputWatch) {
    if (this.header(watch)?.state.kind !== 'running') {
      clearTimeout(watch.timer)
      watch.timer = undefined
    } else if (!watch.pending && watch.timer === undefined) {
      watch.timer = setTimeout(() => this.refreshOutput(watch), refreshMs)
    }
  }

  private resetOutput(watch: OutputWatch) {
    clearTimeout(watch.timer)
    watch.timer = undefined
    watch.pending = undefined
    watch.state = emptyOutput
  }

  stopTask = (sessionId: string, taskId: string, commandId: string) =>
    this.submit({ kind: 'stopBackgroundTask', sessionId, taskId, commandId })

  stopAllTasks = (sessionId: string, commandId: string) =>
    this.submit({ kind: 'stopAllBackgroundTasks', sessionId, commandId })

  resync() {
    // A stalled read from the old connection cannot occupy slots in the new one.
    this.rosterReads = new ConcurrencyLimit(rosterConcurrency)
    this.epoch = undefined
    this.sequence = -1
    this.activeSessions = new Map()
    this.liveSessions.clear()
    this.sessions.clear()
    for (const watch of this.outputs.values()) this.resetOutput(watch)
    this.publish()
  }

  close() {
    this.closed = true
    this.listeners.clear()
    this.resync()
    this.outputs.clear()
    this.selected.clear()
  }
}
