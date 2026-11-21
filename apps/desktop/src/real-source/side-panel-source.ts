import { sidePanelsFromSetting, type SidePanelSource, type StoredSidePanels } from '../app-source/side-panel-source.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The settings key for the side panels. */
export const sidePanelsKey = 'sidePanels'
const key = sidePanelsKey

/** Side panels in the engine's settings store, fed by the settings store and saved on every change. */
export class RealSidePanels implements SidePanelSource {
  private panels: StoredSidePanels = {}
  private sequence = 0
  /** Saves in flight: until they settle, the window's own state wins over echoed events. */
  private pending = 0
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string

  constructor(submit: (command: Command) => Promise<CommandReceipt>, commandId: () => string) {
    this.submit = submit
    this.commandId = commandId
  }

  /** Adopts a settings read unless an event carried a newer value or a save is in flight. */
  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence || this.pending) return
    this.sequence = snapshot.sequence
    this.set(sidePanelsFromSetting(snapshot.settings.find((setting) => setting.key === key)?.value))
  }

  /** A change of the side panels setting; `undefined` is its removal, which closes every panel. */
  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence) return
    this.sequence = sequence
    if (!this.pending) this.set(sidePanelsFromSetting(value))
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
