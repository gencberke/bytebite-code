import { sidePanelsFromSetting, type SidePanelSource, type StoredSidePanels } from '../app-source/side-panel-source.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The settings key for the side panels. */
export const sidePanelsKey = 'sidePanels'
const key = sidePanelsKey

/** Side panels in the engine's settings store, fed by the settings store and saved on every change. */
export class RealSidePanels implements SidePanelSource {
  private panels: StoredSidePanels = {}
  private sequence = 0
  /** Saves queued or in flight: until they settle, the window's own state wins over echoed events. */
  private pending = 0
  private saveQueue = Promise.resolve()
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
    const next = sidePanelsFromSetting(value)
    // A late save echo must not discard a New tab that is still open in this window.
    const current = sidePanelsFromSetting(this.panels)
    const ids = Object.keys(next)
    if (
      ids.length === Object.keys(current).length &&
      ids.every((id) => JSON.stringify(next[id]) === JSON.stringify(current[id]))
    )
      return
    this.set(next)
  }

  read = () => {
    return this.panels
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  save = (panels: StoredSidePanels) => {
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

  private set(panels: StoredSidePanels) {
    this.panels = panels
    for (const listener of this.listeners) listener()
  }
}
