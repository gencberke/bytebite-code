import { sidePanelsFromSetting, type SidePanelSource, type StoredSidePanels } from '../app-source/side-panel-source.ts'
import type {
  ArchivedSessionPage,
  ArchivedSessionQuery,
  Command,
  CommandReceipt,
  EngineUpdate,
  SettingsSnapshot,
  Snapshot
} from '../generated/contracts'

/** The settings key for the side panels. */
export const sidePanelsKey = 'sidePanels'
const key = sidePanelsKey
/** Archived rows per read, the host's page limit, and how many pages a check reads before giving up. */
const archivedPage = 200
const archivedPages = 50

export type ReadArchivedSessions = (query: ArchivedSessionQuery) => Promise<ArchivedSessionPage>

/**
 * Side panels in the engine's settings store, fed by the settings store and saved on every change.
 * A saved panel lasts as long as its Session, archived or not: a deleted Session's panel is left
 * out of every later save, including one for a Session deleted while the app was closed.
 */
export class RealSidePanels implements SidePanelSource {
  private panels: StoredSidePanels = {}
  private sequence = 0
  /** Saves queued or in flight: until they settle, the window's own state wins over echoed events. */
  private pending = 0
  private saveQueue = Promise.resolve()
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string
  private readonly readArchived?: ReadArchivedSessions
  /** Sessions in the engine's active list, as of its latest snapshot; unknown before the first one on a connection. */
  private active?: Set<string>
  private readonly archived = new Set<string>()
  /** Sessions known to be deleted; their panels are never saved again. */
  private readonly gone = new Set<string>()
  /** Saved ids already looked up in the archived list on this connection. */
  private readonly checked = new Set<string>()
  private checking = false
  /** Counts connections, so an archived read begun before a reconnect prunes nothing. */
  private connection = 0
  private loaded = false

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    commandId: () => string,
    readArchived?: ReadArchivedSessions
  ) {
    this.submit = submit
    this.commandId = commandId
    this.readArchived = readArchived
  }

  /** The engine's active Session list, published with every change to it. */
  sessions(snapshot: Pick<Snapshot, 'sessions'>) {
    const first = !this.active
    this.active = new Set(snapshot.sessions.map((session) => session.id))
    // Later deletions arrive as events, so the archived list is consulted once per connection.
    if (first) this.verify()
  }

  /** A deletion prunes at once; an archived Session keeps its panel for reading and restore. */
  sessionEvent(update: EngineUpdate) {
    if (update.kind === 'sessionRemoved') this.forget([update.sessionId])
    else if (update.kind === 'sessionArchived') this.archived.add(update.sessionId)
  }

  /** A new connection checks saved panels again: Sessions may have been deleted meanwhile. */
  resync() {
    this.active = undefined
    this.checked.clear()
    this.connection++
  }

  /** Adopts a settings read unless an event carried a newer value or a save is in flight. */
  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence || this.pending) return
    this.sequence = snapshot.sequence
    this.adopt(snapshot.settings.find((setting) => setting.key === key)?.value)
  }

  /** A change of the side panels setting; `undefined` is its removal, which closes every panel. */
  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence) return
    this.sequence = sequence
    if (this.pending) return
    this.adopt(value)
  }

  private adopt(value: unknown) {
    this.loaded = true
    const next = this.existing(sidePanelsFromSetting(value))
    // A late save echo must not discard a New tab that is still open in this window.
    const current = sidePanelsFromSetting(this.panels)
    const ids = Object.keys(next)
    if (
      ids.length === Object.keys(current).length &&
      ids.every((id) => JSON.stringify(next[id]) === JSON.stringify(current[id]))
    )
      return
    this.set(next)
    this.verify()
  }

  read = () => {
    return this.panels
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  save = (unchecked: StoredSidePanels) => {
    const panels = this.existing(unchecked)
    this.pending += 1
    const settled = () => {
      this.pending -= 1
    }
    this.saveQueue = this.saveQueue
      .then(() =>
        this.submit({
          kind: 'saveSetting',
          commandId: this.commandId(),
          setting: { key, value: sidePanelsFromSetting(panels) }
        })
      )
      .then(settled, settled)
    this.set(panels)
  }

  private existing(panels: StoredSidePanels): StoredSidePanels {
    if (!Object.keys(panels).some((id) => this.gone.has(id))) return panels
    return Object.fromEntries(Object.entries(panels).filter(([id]) => !this.gone.has(id)))
  }

  private forget(ids: string[]) {
    for (const id of ids) {
      this.gone.add(id)
      this.active?.delete(id)
      this.archived.delete(id)
    }
    if (ids.some((id) => id in this.panels)) this.save(this.panels)
  }

  /**
   * Saved panels whose Session is in neither list are looked up among the archived Sessions; the
   * ones not found there were deleted. A failed or incomplete read prunes nothing.
   */
  private verify() {
    const readArchived = this.readArchived
    if (!this.active || !readArchived || !this.loaded || this.checking) return
    const connection = this.connection
    // Read live: a Session can be created or restored while the archived list is read.
    const unknown = (id: string) =>
      !!this.active && !this.active.has(id) && !this.archived.has(id) && !this.gone.has(id)
    const candidates = Object.keys(this.panels).filter((id) => unknown(id) && !this.checked.has(id))
    if (!candidates.length) return
    for (const id of candidates) this.checked.add(id)
    this.checking = true
    void (async () => {
      const archived = new Set<string>()
      let cursor: string | null = null
      for (let page = 0; page < archivedPages; page++) {
        const result: ArchivedSessionPage = await readArchived({ cursor, limit: archivedPage })
        for (const session of result.sessions) archived.add(session.sessionId)
        cursor = result.nextCursor
        if (!cursor) return archived
      }
    })().then(
      (archived) => {
        this.checking = false
        // A reconnect during the read makes it stale: check again against the new connection.
        if (connection !== this.connection) return this.verify()
        if (!archived) return
        for (const id of archived) this.archived.add(id)
        // Membership can change while the list is read; only a Session still unknown was deleted.
        const deleted = candidates.filter(unknown)
        if (deleted.length) this.forget(deleted)
        this.verify()
      },
      () => {
        this.checking = false
      }
    )
  }

  private set(panels: StoredSidePanels) {
    this.panels = panels
    for (const listener of this.listeners) listener()
  }
}
