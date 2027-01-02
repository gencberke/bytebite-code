import {
  defaultSidebarPreferences,
  sidebarPreferencesFromSetting,
  type SidebarPreferences,
  type SidebarPreferencesSource
} from '../app-source/sidebar-preferences-source.ts'
import { sameProjectSorts } from '../lib/project-sort.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The settings key of the sidebar view, Activity grouping, card layout and Project orders. */
export const sidebarPreferencesKey = 'general.sidebar'
const key = sidebarPreferencesKey

const same = (a: SidebarPreferences, b: SidebarPreferences) =>
  a.view === b.view &&
  a.activityGrouping.attention === b.activityGrouping.attention &&
  a.activityGrouping.lastActivity === b.activityGrouping.lastActivity &&
  a.cards.layout === b.cards.layout &&
  a.cards.harness === b.cards.harness &&
  a.cards.computerNames === b.cards.computerNames &&
  sameProjectSorts(a.projectSort, b.projectSort)

/**
 * The sidebar choices in the engine's settings store, fed by the settings store's reads and events.
 * Saves go out in the order they were chosen; while one is pending the window keeps showing the
 * newest choice, and a failed last save shows the last saved choice again.
 */
export class RealSidebarPreferences implements SidebarPreferencesSource {
  private shown = defaultSidebarPreferences
  private committed = defaultSidebarPreferences
  private sequence = 0
  private lastAttempt = 0
  private pending = 0
  private saveQueue: Promise<unknown> = Promise.resolve()
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string

  constructor(submit: (command: Command) => Promise<CommandReceipt>, commandId: () => string) {
    this.submit = submit
    this.commandId = commandId
  }

  /** Adopts a settings read unless an event already carried a newer value. */
  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence) return
    this.adopt(snapshot.sequence, snapshot.settings.find((setting) => setting.key === key)?.value)
  }

  /** A change of the sidebar setting; `undefined` is its removal. */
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

  choose = (patch: Partial<SidebarPreferences>): Promise<CommandReceipt> => {
    const next = { ...this.shown, ...patch }
    const commandId = this.commandId()
    if (same(next, this.shown)) return Promise.resolve(receipt(commandId, true, null))
    const attempt = ++this.lastAttempt
    this.pending = attempt
    this.show(next)
    const save = this.saveQueue.then(() => this.persist(attempt, commandId, next))
    this.saveQueue = save
    return save
  }

  private async persist(attempt: number, commandId: string, value: SidebarPreferences): Promise<CommandReceipt> {
    // An event during the save carries the store's newer value, which the receipt must not undo.
    const sequence = this.sequence
    let result: CommandReceipt
    try {
      result = await this.submit({ kind: 'saveSetting', commandId, setting: { key, value } })
    } catch (cause) {
      result = receipt(commandId, false, (cause instanceof Error ? cause.message : String(cause)) || null)
    }
    if (result.accepted && this.sequence === sequence) this.committed = value
    if (attempt === this.pending) {
      this.pending = 0
      // A failed save returns the sidebar to the last saved choice, which stays in use.
      if (!same(this.shown, this.committed)) this.show(this.committed)
    }
    return result
  }

  private adopt(sequence: number, value: unknown) {
    this.sequence = sequence
    this.committed = sidebarPreferencesFromSetting(value)
    if (!this.pending && !same(this.shown, this.committed)) this.show(this.committed)
  }

  private show(value: SidebarPreferences) {
    this.shown = value
    for (const listener of this.listeners) listener()
  }
}

function receipt(commandId: string, accepted: boolean, error: string | null): CommandReceipt {
  return { commandId, accepted, sessionId: null, turnId: null, projectId: null, error }
}
