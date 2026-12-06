import {
  defaultNotificationPreferences,
  type NotificationHost,
  type NotificationPermission,
  type NotificationPreferences,
  type NotificationSettingsSource,
  type NotificationSettingsState
} from '../app-source/notifications-source.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The saved notification preferences (notifications spec, settings-storage spec). */
export const notificationsKey = 'notifications'

/** A missing or malformed value keeps each preference at its default. */
export function notificationPreferencesFromSetting(value: unknown): NotificationPreferences {
  const saved = typeof value === 'object' && value !== null ? (value as Partial<NotificationPreferences>) : {}
  const flag = (key: keyof NotificationPreferences) =>
    typeof saved[key] === 'boolean' ? saved[key] : defaultNotificationPreferences[key]
  return { enabled: flag('enabled'), workCompletes: flag('workCompletes'), inputNeeded: flag('inputNeeded') }
}

const same = (a: NotificationPreferences, b: NotificationPreferences) =>
  a.enabled === b.enabled && a.workCompletes === b.workCompletes && a.inputNeeded === b.inputNeeded

function receipt(commandId: string, accepted: boolean, error: string | null): CommandReceipt {
  return { commandId, accepted, sessionId: null, turnId: null, projectId: null, error }
}

/**
 * The Notifications page over the engine's settings store and the host's permission (GEN-41).
 * Saves go out in the order they were chosen; while one is pending the switches show the newest
 * choice, and a failed last save shows the saved preferences again, which stay in use.
 */
export class RealNotificationSettings implements NotificationSettingsSource {
  private state: NotificationSettingsState = { preferences: defaultNotificationPreferences, asking: false }
  private saved = defaultNotificationPreferences
  private sequence = -1
  private lastAttempt = 0
  private pending = 0
  /** Counts permission reads; an older read's answer never replaces a newer one. */
  private permissionRead = 0
  private enabling = false
  private saveQueue: Promise<unknown> = Promise.resolve()
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string
  private readonly host: NotificationHost
  private readonly stopForeground: () => void

  constructor(submit: (command: Command) => Promise<CommandReceipt>, commandId: () => string, host: NotificationHost) {
    this.submit = submit
    this.commandId = commandId
    this.host = host
    // macOS can change the permission while the app is in the background. Only the open page
    // shows it, and opening the page reads it, so a closed page asks macOS nothing on each focus.
    this.stopForeground = host.onForeground(() => {
      if (this.listeners.size) this.refreshPermission()
    })
    this.refreshPermission()
  }

  /** What delivery follows: the saved preferences, not a choice still saving. */
  preferences = () => this.saved

  read = () => this.state

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  onOpenSession = (listener: (sessionId: string) => void) => this.host.onClick(listener)

  /** Adopts a settings read unless an event already carried a newer value. */
  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence) return
    this.adopt(snapshot.sequence, snapshot.settings.find((setting) => setting.key === notificationsKey)?.value)
  }

  /** A change of the preferences; `undefined` is their removal, which restores the defaults. */
  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence) return
    this.adopt(sequence, value)
  }

  refreshPermission = () => {
    const read = ++this.permissionRead
    const answer = (permission: NotificationPermission) => {
      if (read === this.permissionRead && permission !== this.state.permission) this.publish({ permission })
    }
    void this.host.permission().then(answer, () => answer('unavailable'))
  }

  setEnabled = async (enabled: boolean): Promise<CommandReceipt> => {
    if (!enabled) {
      const saved = this.save({ ...this.state.preferences, enabled: false })
      // Delivery stops at once; shown notifications and the Dock badge go with it.
      void this.host.remove().catch(() => {})
      return saved
    }
    const commandId = this.commandId()
    if (this.enabling) return receipt(commandId, true, null)
    this.enabling = true
    ++this.permissionRead
    let permission: NotificationPermission
    try {
      permission = await this.host.permission()
      // Only a permission never asked for shows the page asking macOS; otherwise macOS asks nothing.
      if (permission === 'notDetermined') {
        this.publish({ asking: true })
        permission = await this.host.requestPermission()
      }
    } catch {
      permission = 'unavailable'
    } finally {
      this.enabling = false
    }
    ++this.permissionRead
    this.publish({ asking: false, permission })
    // Denied or unavailable leaves the switch off; the page says why.
    if (permission !== 'authorized') return receipt(commandId, true, null)
    return this.save({ ...this.state.preferences, enabled: true })
  }

  setCategories = (change: Partial<Pick<NotificationPreferences, 'workCompletes' | 'inputNeeded'>>) =>
    this.save({ ...this.state.preferences, ...change })

  close() {
    this.stopForeground()
    this.listeners.clear()
  }

  private save(preferences: NotificationPreferences): Promise<CommandReceipt> {
    const commandId = this.commandId()
    if (same(preferences, this.state.preferences) && !this.pending)
      return Promise.resolve(receipt(commandId, true, null))
    const attempt = ++this.lastAttempt
    this.pending = attempt
    this.publish({ preferences })
    const save = this.saveQueue.then(() => this.persist(attempt, commandId, preferences))
    this.saveQueue = save
    return save
  }

  private async persist(
    attempt: number,
    commandId: string,
    preferences: NotificationPreferences
  ): Promise<CommandReceipt> {
    // An event during the save carries the store's newer value, which the receipt must not undo.
    const sequence = this.sequence
    let result: CommandReceipt
    try {
      result = await this.submit({
        kind: 'saveSetting',
        commandId,
        setting: { key: notificationsKey, value: preferences }
      })
    } catch (cause) {
      result = receipt(commandId, false, (cause instanceof Error ? cause.message : String(cause)) || null)
    }
    if (result.accepted && this.sequence === sequence) this.saved = preferences
    if (attempt === this.pending) {
      this.pending = 0
      if (!same(this.state.preferences, this.saved)) this.publish({ preferences: this.saved })
    }
    return result
  }

  private adopt(sequence: number, value: unknown) {
    this.sequence = sequence
    this.saved = notificationPreferencesFromSetting(value)
    if (!this.pending && !same(this.state.preferences, this.saved)) this.publish({ preferences: this.saved })
  }

  private publish(patch: Partial<NotificationSettingsState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }
}
