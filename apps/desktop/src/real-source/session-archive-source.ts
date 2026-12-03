import { invoke } from '@tauri-apps/api/core'
import type { ArchivedSessionsState, SessionArchiveSource } from '../app-source/session-archive-source'
import type {
  ArchivedSessionPage,
  ArchivedSessionQuery,
  Command,
  CommandReceipt,
  EngineEvent,
  SettingsSnapshot
} from '../generated/contracts'

/** The saved inactivity period: whole days from 1 to 90; no value means Off. */
export const inactivityArchiveKey = 'general.archiveAfterInactiveDays'
export const inactivityArchiveDays = { min: 1, max: 90 } as const
/** Rows per read of the archived list; a reread after a change covers what was shown, up to the host's 200. */
const pageSize = 50
const maxPage = 200

export type SessionArchiveTransport = {
  dispatch: (command: Command) => Promise<CommandReceipt>
  readArchived: (query: ArchivedSessionQuery) => Promise<ArchivedSessionPage>
  readSettings: () => Promise<SettingsSnapshot>
}

/** The period a saved value selects, as the engine reads it: anything but 1 to 90 whole days is Off. */
export function inactivityPeriodFromSetting(value: unknown): number | null {
  return typeof value === 'number' &&
    Number.isInteger(value) &&
    value >= inactivityArchiveDays.min &&
    value <= inactivityArchiveDays.max
    ? value
    : null
}

function errorText(error: unknown, fallback: string) {
  return error instanceof Error ? error.message || fallback : typeof error === 'string' && error ? error : fallback
}

const closedList: ArchivedSessionsState = {
  status: 'closed',
  sessions: [],
  hasMore: false,
  loadingMore: false,
  restoring: new Set(),
  restoreErrors: {}
}

/**
 * Archive and restore Sessions, list archived ones and choose the inactivity period (GEN-45).
 * A refusal, such as a Session that still has work, arrives as a receipt with its reason;
 * membership changes arrive on the engine connection as `sessionArchived` and `sessionChanged`,
 * and the open archived list follows them without a reload.
 */
export class RealSessionArchive implements SessionArchiveSource {
  private readonly transport: SessionArchiveTransport
  private readonly commandId: () => string
  private list = closedList
  private cursor: string | null = null
  /** Each read of the list; an older read's answer is dropped. */
  private generation = 0
  /** Active reread loop token, so bursts coalesce into one trailing read and close/reopen stays clean. */
  private readerId = 0
  private activeReader: number | null = null
  private rereadAgain = false
  /** The read whose failure the list shows, so Retry repeats that read: the first page or a reread, or Show more. */
  private failedRead?: 'reread' | 'loadMore'
  /** How many hold the list open (Settings and the sidebar may at once). */
  private openers = 0
  private count?: number
  private countWatchers = 0
  private countReading = false
  private countAgain = false
  private readonly listeners = new Set<() => void>()

  constructor(transport: SessionArchiveTransport, commandId: () => string) {
    this.transport = transport
    this.commandId = commandId
  }

  archive = (sessionId: string) =>
    this.transport.dispatch({ kind: 'archiveSession', commandId: this.commandId(), sessionId })

  restore = async (sessionId: string): Promise<CommandReceipt> => {
    if (this.list.status !== 'closed') {
      const { [sessionId]: _, ...restoreErrors } = this.list.restoreErrors
      this.publish({ restoring: new Set(this.list.restoring).add(sessionId), restoreErrors })
    }
    let receipt: CommandReceipt
    try {
      receipt = await this.transport.dispatch({ kind: 'restoreSession', commandId: this.commandId(), sessionId })
    } catch (error) {
      receipt = {
        commandId: '',
        accepted: false,
        sessionId,
        turnId: null,
        projectId: null,
        error: errorText(error, 'The Session could not be restored.')
      }
    }
    // A restore from the Session's own composer happens while the list is closed too.
    if (receipt.accepted) this.rereadCount()
    if (this.list.status !== 'closed') {
      const restoring = new Set(this.list.restoring)
      restoring.delete(sessionId)
      if (receipt.accepted) {
        this.publish({ restoring, sessions: this.without(sessionId) })
        if (this.activeReader !== null) this.scheduleReread(true)
      } else
        this.publish({
          restoring,
          restoreErrors: {
            ...this.list.restoreErrors,
            [sessionId]: receipt.error || 'The Session could not be restored.'
          }
        })
    }
    return receipt
  }

  /** Newest archived first; pass the previous page's `nextCursor` to continue. */
  listArchived = (cursor: string | null = null, limit: number | null = null) =>
    this.transport.readArchived({ cursor, limit })

  /** Whole days, or null when automatic archive is Off. */
  readInactivityPeriod = async () => {
    const { settings } = await this.transport.readSettings()
    return inactivityPeriodFromSetting(settings.find((setting) => setting.key === inactivityArchiveKey)?.value)
  }

  /** Whole days from 1 to 90, or null to turn automatic archive off. */
  setInactivityPeriod = (days: number | null) =>
    this.transport.dispatch({ kind: 'setInactivityArchive', commandId: this.commandId(), days })

  readArchived = () => this.list

  subscribeArchived = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  openArchived = () => {
    this.openers++
    if (this.list.status !== 'closed') return
    this.publish({ status: 'loading' })
    this.scheduleReread()
  }

  closeArchived = () => {
    this.openers = Math.max(0, this.openers - 1)
    if (!this.openers) this.reset()
  }

  readArchivedCount = () => this.count

  watchArchivedCount = () => {
    if (this.countWatchers++ === 0) this.rereadCount()
    let held = true
    return () => {
      if (held) this.countWatchers--
      held = false
    }
  }

  private reset() {
    this.generation++
    this.activeReader = null
    this.rereadAgain = false
    this.cursor = null
    this.failedRead = undefined
    if (this.list.status !== 'closed') this.publish(closedList)
  }

  retryArchived = () => {
    if (this.list.status === 'error') {
      this.publish({ status: 'loading', error: undefined })
      this.scheduleReread(true)
    } else if (this.list.error && this.failedRead === 'reread') {
      this.publish({ error: undefined })
      this.scheduleReread(true)
    } else if (this.list.error) this.loadMoreArchived()
  }

  loadMoreArchived = () => {
    if (this.list.status !== 'ready' || !this.cursor || this.list.loadingMore) return
    const generation = this.generation
    const cursor = this.cursor
    this.failedRead = undefined
    this.publish({ loadingMore: true, error: undefined })
    this.transport.readArchived({ cursor, limit: pageSize }).then(
      (page) => {
        if (generation !== this.generation) return
        const known = new Set(this.list.sessions.map((session) => session.sessionId))
        this.cursor = page.nextCursor ?? null
        this.publish({
          loadingMore: false,
          sessions: [...this.list.sessions, ...page.sessions.filter((session) => !known.has(session.sessionId))],
          hasMore: !!this.cursor
        })
      },
      (error: unknown) => {
        if (generation !== this.generation) return
        this.failedRead = 'loadMore'
        this.publish({ loadingMore: false, error: errorText(error, 'More archived Sessions could not be read.') })
      }
    )
  }

  /** Membership changes: a newly archived Session rereads the list; a restored or deleted one leaves it. */
  event(event: EngineEvent) {
    const update = event.update
    // Restores go through `restore` and recount there; an archive or a deletion may change the count.
    if (update.kind === 'sessionArchived' || update.kind === 'sessionRemoved') this.rereadCount()
    if (this.list.status === 'closed') return
    if (update.kind === 'sessionArchived') {
      if (!this.list.sessions.some((session) => session.sessionId === update.sessionId)) this.scheduleReread()
    } else if (update.kind === 'sessionChanged' || update.kind === 'sessionRemoved') {
      const id = update.kind === 'sessionChanged' ? update.session.id : update.sessionId
      if (this.list.sessions.some((session) => session.sessionId === id))
        this.publish({ sessions: this.without(id), restoreErrors: this.withoutError(id) })
      else if (id in this.list.restoreErrors) this.publish({ restoreErrors: this.withoutError(id) })
      // Drop any in-flight reread whose older snapshot might still contain the restored or deleted row.
      if (this.activeReader !== null) this.scheduleReread(true)
    }
  }

  /** A stream gap may have hidden membership changes. */
  resync() {
    this.rereadCount()
    if (this.list.status !== 'closed') this.scheduleReread(true)
  }

  close() {
    this.openers = 0
    this.countWatchers = 0
    this.reset()
    this.listeners.clear()
  }

  /** One count read at a time, plus at most one trailing read for changes that arrived meanwhile. */
  private rereadCount() {
    if (!this.countWatchers) return
    if (this.countReading) {
      this.countAgain = true
      return
    }
    this.countReading = true
    this.transport
      .readArchived({ cursor: null, limit: 1 })
      .then(
        (page) => {
          if (page.total === this.count) return
          this.count = page.total
          for (const listener of this.listeners) listener()
        },
        // A failed read keeps the last count; the next change reads again.
        () => undefined
      )
      .finally(() => {
        this.countReading = false
        if (!this.countAgain) return
        this.countAgain = false
        this.rereadCount()
      })
  }

  /** Coalesces concurrent rereads into one in-flight read plus at most one trailing reread. */
  private scheduleReread(invalidate = false) {
    if (invalidate) this.generation++
    if (this.activeReader !== null) {
      this.rereadAgain = true
      return
    }
    void this.runReread()
  }

  /** Reads from the start, covering as many rows as are shown, so a change keeps the reader's place. */
  private async runReread() {
    const reader = ++this.readerId
    this.activeReader = reader
    try {
      do {
        this.rereadAgain = false
        const generation = ++this.generation
        const limit = Math.min(maxPage, Math.max(pageSize, this.list.sessions.length))
        try {
          const page = await this.transport.readArchived({ cursor: null, limit })
          if (generation !== this.generation || this.activeReader !== reader) continue
          this.cursor = page.nextCursor ?? null
          this.failedRead = undefined
          // A restore failure belongs to its row; a Session no longer listed takes it away.
          const listed = new Set(page.sessions.map((session) => session.sessionId))
          const restoreErrors = Object.fromEntries(
            Object.entries(this.list.restoreErrors).filter(([id]) => listed.has(id))
          )
          this.publish({
            status: 'ready',
            sessions: page.sessions,
            hasMore: !!this.cursor,
            loadingMore: false,
            restoreErrors,
            error: undefined
          })
        } catch (error) {
          if (generation !== this.generation || this.activeReader !== reader) continue
          this.failedRead = 'reread'
          // A failed reread after the first keeps what was shown; the first read offers Retry.
          if (this.list.status === 'ready')
            this.publish({ error: errorText(error, 'Archived Sessions could not be read.') })
          else this.publish({ status: 'error', error: errorText(error, 'Archived Sessions could not be read.') })
        }
      } while (this.rereadAgain && this.activeReader === reader && this.list.status !== 'closed')
    } finally {
      if (this.activeReader === reader) {
        this.activeReader = null
        this.rereadAgain = false
      }
    }
  }

  private without(sessionId: string) {
    return this.list.sessions.filter((session) => session.sessionId !== sessionId)
  }

  private withoutError(sessionId: string) {
    const { [sessionId]: _, ...restoreErrors } = this.list.restoreErrors
    return restoreErrors
  }

  private publish(patch: Partial<ArchivedSessionsState>) {
    this.list = { ...this.list, ...patch }
    for (const listener of this.listeners) listener()
  }
}

export function createRealSessionArchive(dispatch?: (command: Command) => Promise<CommandReceipt>) {
  return new RealSessionArchive(
    {
      dispatch: dispatch ?? ((command) => invoke<CommandReceipt>('dispatch', { command })),
      readArchived: (query) => invoke<ArchivedSessionPage>('read_archived_sessions', { query }),
      readSettings: () => invoke<SettingsSnapshot>('read_settings')
    },
    () => crypto.randomUUID()
  )
}
