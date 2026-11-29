import { invoke } from '@tauri-apps/api/core'
import type {
  ArchivedSessionPage,
  ArchivedSessionQuery,
  Command,
  CommandReceipt,
  SettingsSnapshot
} from '../generated/contracts'

/** The saved inactivity period: whole days from 1 to 90; no value means Off. */
export const inactivityArchiveKey = 'general.archiveAfterInactiveDays'
export const inactivityArchiveDays = { min: 1, max: 90 } as const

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

/**
 * Archive and restore Sessions, list archived ones and choose the inactivity period (GEN-45).
 * A refusal, such as a Session that still has work, arrives as a receipt with its reason;
 * membership changes arrive on the engine connection as `sessionArchived` and `sessionChanged`.
 */
export class RealSessionArchive {
  private readonly transport: SessionArchiveTransport
  private readonly commandId: () => string

  constructor(transport: SessionArchiveTransport, commandId: () => string) {
    this.transport = transport
    this.commandId = commandId
  }

  archive = (sessionId: string) =>
    this.transport.dispatch({ kind: 'archiveSession', commandId: this.commandId(), sessionId })

  restore = (sessionId: string) =>
    this.transport.dispatch({ kind: 'restoreSession', commandId: this.commandId(), sessionId })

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
}

export function createRealSessionArchive() {
  return new RealSessionArchive(
    {
      dispatch: (command) => invoke<CommandReceipt>('dispatch', { command }),
      readArchived: (query) => invoke<ArchivedSessionPage>('read_archived_sessions', { query }),
      readSettings: () => invoke<SettingsSnapshot>('read_settings')
    },
    () => crypto.randomUUID()
  )
}
