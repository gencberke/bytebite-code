import type { Command, CommandReceipt, EngineEvent, SettingsSnapshot } from '../generated/contracts'
import { appearanceKey, RealAppearance } from './appearance-source.ts'
import { RealSettings } from './settings-source.ts'
import { RealSidePanels, sidePanelsKey } from './side-panel-source.ts'

/**
 * The engine's settings store as the window sees it: one read on load and on resync, and each
 * settings event applied once. Appearance, side panels and the settings form are views over it; each
 * view keeps its own drafts and saves, so a refused write to one key never holds back another.
 */
export class SettingsStore {
  readonly appearance: RealAppearance
  readonly sidePanels: RealSidePanels
  readonly settings: RealSettings
  private generation = 0
  private readonly readSettings: () => Promise<SettingsSnapshot>

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    readSettings: () => Promise<SettingsSnapshot>,
    commandId: () => string
  ) {
    this.readSettings = readSettings
    this.appearance = new RealAppearance(submit, commandId)
    this.sidePanels = new RealSidePanels(submit, commandId)
    this.settings = new RealSettings(submit, readSettings, () => void this.load(), commandId)
  }

  /** Reads every setting. Startup awaits this so the first paint already has the saved theme. */
  async load() {
    const generation = ++this.generation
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
    if (generation === this.generation) this.settings.loaded(snapshot)
  }

  event(event: EngineEvent) {
    const update = event.update
    if (update.kind !== 'settingChanged' && update.kind !== 'settingRemoved') return
    const key = update.kind === 'settingChanged' ? update.setting.key : update.key
    const value = update.kind === 'settingChanged' ? update.setting.value : undefined
    if (key === appearanceKey) this.appearance.setting(event.sequence, value)
    else if (key === sidePanelsKey) this.sidePanels.setting(event.sequence, value)
    else this.settings.setting(key, event.sequence, value)
  }

  close() {
    this.settings.close()
  }
}
