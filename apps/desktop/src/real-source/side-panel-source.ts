import { sidePanelsFromSetting, type SidePanelSource, type StoredSidePanels } from '../app-source/side-panel-source.ts'
import type { Command, CommandReceipt, EngineEvent, SettingsSnapshot } from '../generated/contracts'

/** The settings key for the side panels. */
const key = 'sidePanels'

/** Side panels in the engine's settings store, read at startup and saved on every change. */
export class RealSidePanels implements SidePanelSource {
  private panels: StoredSidePanels = {}
  private sequence = 0
  /** Saves in flight: until they settle, the window's own state wins over echoed events. */
  private pending = 0
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly readSettings: () => Promise<SettingsSnapshot>
  private readonly commandId: () => string

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    readSettings: () => Promise<SettingsSnapshot>,
    commandId: () => string
  ) {
    this.submit = submit
    this.readSettings = readSettings
    this.commandId = commandId
  }

  async load() {
    try {
      const snapshot = await this.readSettings()
      if (snapshot.sequence < this.sequence || this.pending) return
      this.sequence = snapshot.sequence
      this.set(sidePanelsFromSetting(snapshot.settings.find((setting) => setting.key === key)?.value))
    } catch {
      // Without a store every panel starts closed.
    }
  }

  event(event: EngineEvent) {
    const update = event.update
    if (event.sequence <= this.sequence) return
    const ours =
      (update.kind === 'settingChanged' && update.setting.key === key) ||
      (update.kind === 'settingRemoved' && update.key === key)
    if (!ours) return
    this.sequence = event.sequence
    if (!this.pending) this.set(update.kind === 'settingChanged' ? sidePanelsFromSetting(update.setting.value) : {})
  }

  read() {
    return this.panels
  }

  subscribe(listener: () => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  save(panels: StoredSidePanels) {
    this.set(panels)
    this.pending += 1
    void this.submit({ kind: 'saveSetting', commandId: this.commandId(), setting: { key, value: panels } })
      .catch(() => undefined)
      .finally(() => {
        this.pending -= 1
      })
  }

  private set(panels: StoredSidePanels) {
    this.panels = panels
    for (const listener of this.listeners) listener()
  }
}
