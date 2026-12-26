import type { Command, CommandReceipt, EngineEvent, SettingsSnapshot } from '../generated/contracts'
import { appearanceKey, RealAppearance } from './appearance-source.ts'
import { firstRunKey, RealFirstRun } from './first-run-source.ts'
import { archiveRetentionKey, outputRetentionKey, RealInactivityArchive } from './inactivity-archive-setting.ts'
import { MarkdownModeSetting, markdownModeKey } from './markdown-mode-setting.ts'
import { notificationsKey, RealNotificationSettings } from './notification-settings.ts'
import type { NotificationHost } from '../app-source/notifications-source.ts'
import { RealSettings } from './settings-source.ts'
import { RealSidePanels, sidePanelsKey, type ReadArchivedSessions } from './side-panel-source.ts'
import { inactivityArchiveKey } from './session-archive-source.ts'
import { RealSidebarPreferences, sidebarPreferencesKey } from './sidebar-preferences-source.ts'

/**
 * The engine's settings store as the window sees it: a startup read, reconciliation at subscription,
 * and each settings event applied once. Appearance, side panels, the sidebar and the settings form each
 * keep their own drafts and saves, so a refused write to one key never holds back another.
 */
export class SettingsStore {
  readonly appearance: RealAppearance
  readonly sidePanels: RealSidePanels
  readonly sidebarPreferences: RealSidebarPreferences
  readonly settings: RealSettings
  readonly markdownMode: MarkdownModeSetting
  readonly firstRun: RealFirstRun
  readonly inactivityArchive: RealInactivityArchive
  readonly archiveRetention: RealInactivityArchive
  readonly outputRetention: RealInactivityArchive
  /** Absent without a host that can deliver notifications. */
  readonly notifications?: RealNotificationSettings
  private generation = 0
  private latestRead?: Promise<number | undefined>
  private readonly readSettings: () => Promise<SettingsSnapshot>

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    readSettings: () => Promise<SettingsSnapshot>,
    commandId: () => string,
    readArchived?: ReadArchivedSessions,
    notificationHost?: NotificationHost
  ) {
    this.readSettings = readSettings
    this.appearance = new RealAppearance(submit, commandId)
    this.sidePanels = new RealSidePanels(submit, commandId, readArchived)
    this.sidebarPreferences = new RealSidebarPreferences(submit, commandId)
    this.markdownMode = new MarkdownModeSetting(submit, commandId)
    this.firstRun = new RealFirstRun(submit, commandId)
    this.inactivityArchive = new RealInactivityArchive(submit, commandId)
    this.outputRetention = new RealInactivityArchive(submit, commandId, outputRetentionKey)
    this.archiveRetention = new RealInactivityArchive(submit, commandId, archiveRetentionKey)
    if (notificationHost) this.notifications = new RealNotificationSettings(submit, commandId, notificationHost)
    this.settings = new RealSettings(submit, readSettings, () => void this.load(), commandId)
  }

  /** Reads every setting. Startup awaits this so the first paint already has the saved theme. */
  load() {
    this.latestRead = this.read(++this.generation)
    return this.latestRead
  }

  /** Close the gap between a settings read and the first snapshot of each subscription. */
  async synchronize(sequence: number) {
    const read = this.latestRead
    // A startup read requested after subscription already covers the gap.
    if (!read) return
    const readSequence = await read
    if (this.latestRead === read && (readSequence === undefined || readSequence < sequence)) await this.load()
  }

  private async read(generation: number) {
    this.settings.loading()
    let snapshot: SettingsSnapshot
    try {
      snapshot = await this.readSettings()
    } catch (error) {
      // Appearance and side panels keep their defaults; the settings form offers Retry.
      if (generation === this.generation) this.settings.loadFailed(error)
      return
    }
    // Each view rejects a read older than what it already holds; only the latest read settles the form.
    this.appearance.snapshot(snapshot)
    this.sidePanels.snapshot(snapshot)
    this.sidebarPreferences.snapshot(snapshot)
    this.firstRun.snapshot(snapshot)
    this.inactivityArchive.snapshot(snapshot)
    this.archiveRetention.snapshot(snapshot)
    this.outputRetention.snapshot(snapshot)
    this.notifications?.snapshot(snapshot)
    this.markdownMode.setting(snapshot.sequence, snapshot.settings.find(({ key }) => key === markdownModeKey)?.value)
    if (generation === this.generation) this.settings.loaded(snapshot)
    return snapshot.sequence
  }

  event(event: EngineEvent) {
    const update = event.update
    if (update.kind !== 'settingChanged' && update.kind !== 'settingRemoved') return
    const key = update.kind === 'settingChanged' ? update.setting.key : update.key
    const value = update.kind === 'settingChanged' ? update.setting.value : undefined
    if (key === appearanceKey) this.appearance.setting(event.sequence, value)
    else if (key === sidePanelsKey) this.sidePanels.setting(event.sequence, value)
    else if (key === sidebarPreferencesKey) this.sidebarPreferences.setting(event.sequence, value)
    else if (key === firstRunKey) this.firstRun.setting(event.sequence, value)
    else if (key === markdownModeKey) this.markdownMode.setting(event.sequence, value)
    else if (key === inactivityArchiveKey) this.inactivityArchive.setting(event.sequence, value)
    else if (key === outputRetentionKey) this.outputRetention.setting(event.sequence, value)
    else if (key === archiveRetentionKey) this.archiveRetention.setting(event.sequence, value)
    else if (key === notificationsKey) this.notifications?.setting(event.sequence, value)
    else this.settings.setting(key, event.sequence, value)
  }

  close() {
    this.latestRead = undefined
    this.settings.close()
    this.notifications?.close()
  }
}
