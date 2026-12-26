import type { InactivityArchiveSource } from '../app-source/session-archive-source'
import { archivePeriods, outputPeriods } from '../lib/archive-periods.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'
import { inactivityArchiveKey, inactivityPeriodFromSetting } from './session-archive-source.ts'

export const outputRetentionKey = 'general.deleteOutputAfterDays'
type PeriodKey = typeof inactivityArchiveKey | typeof archiveRetentionKey | typeof outputRetentionKey
export const archiveRetentionKey = 'general.deleteAfterArchivedDays'

/**
 * One of the independent periods in the engine's settings store, fed by the settings store's reads and
 * events (GEN-45). Saves go out in the order they were chosen; deletion only displays a committed
 * period so a pending or rejected change never promises protection prematurely.
 */
export class RealInactivityArchive implements InactivityArchiveSource {
  private shown: number | null | undefined = undefined
  private committed: number | null = null
  private sequence = 0
  private lastAttempt = 0
  private pending = 0
  private saveQueue: Promise<unknown> = Promise.resolve()
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly key: PeriodKey
  private readonly commandId: () => string

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    commandId: () => string,
    key: PeriodKey = inactivityArchiveKey
  ) {
    this.key = key
    this.submit = submit
    this.commandId = commandId
  }

  /** Adopts a settings read unless an event already carried a newer value. */
  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence) return
    this.adopt(snapshot.sequence, snapshot.settings.find((setting) => setting.key === this.key)?.value)
  }

  /** A change of the period; `undefined` is its removal, which is Off. */
  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence) return
    this.adopt(sequence, value)
  }

  read = () => this.shown

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  choose = (days: number | null): Promise<CommandReceipt> => {
    const commandId = this.commandId()
    if (!this.pending && days === this.shown) return Promise.resolve(receipt(commandId, true, null))
    const attempt = ++this.lastAttempt
    this.pending = attempt
    if (this.key === inactivityArchiveKey) this.show(days)
    const save = this.saveQueue.then(() => this.persist(attempt, commandId, days))
    this.saveQueue = save
    return save
  }

  private async persist(attempt: number, commandId: string, days: number | null): Promise<CommandReceipt> {
    // An event during the save carries the store's newer value, which the receipt must not undo.
    const sequence = this.sequence
    let result: CommandReceipt
    try {
      const key = this.key
      result = await this.submit(
        key === inactivityArchiveKey
          ? { kind: 'setInactivityArchive', commandId, days }
          : days === null
            ? { kind: 'clearSetting', commandId, key }
            : { kind: 'saveSetting', commandId, setting: { key, value: days } }
      )
    } catch (cause) {
      result = receipt(commandId, false, (cause instanceof Error ? cause.message : String(cause)) || null)
    }
    if (result.accepted && this.sequence === sequence) this.committed = days
    if (this.key !== inactivityArchiveKey && this.shown !== this.committed) this.show(this.committed)
    if (attempt === this.pending) {
      this.pending = 0
      // A failed save returns to the last saved period, which stays in use.
      if (this.shown !== this.committed) this.show(this.committed)
    }
    return result
  }

  private adopt(sequence: number, value: unknown) {
    this.sequence = sequence
    const days = inactivityPeriodFromSetting(value)
    const choices =
      this.key === outputRetentionKey ? outputPeriods : this.key === archiveRetentionKey ? archivePeriods : undefined
    this.committed = choices && days !== null && !choices.includes(days) ? null : days
    if ((!this.pending || this.key !== inactivityArchiveKey) && this.shown !== this.committed) this.show(this.committed)
  }

  private show(value: number | null) {
    this.shown = value
    for (const listener of this.listeners) listener()
  }
}

function receipt(commandId: string, accepted: boolean, error: string | null): CommandReceipt {
  return { commandId, accepted, sessionId: null, turnId: null, projectId: null, error }
}
