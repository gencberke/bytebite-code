import {
  appearanceFromSetting,
  defaultAppearance,
  type AppearanceSource,
  type AppearanceState
} from '../app-source/appearance-source.ts'
import type {
  AppearancePreferences,
  Command,
  CommandReceipt,
  EngineEvent,
  SettingsSnapshot
} from '../generated/contracts'

/** The settings key shared with the host (`APPEARANCE_SETTING_KEY` in the contracts). */
const key = 'appearance'

/**
 * Appearance in the engine's settings store. The host applies the window material from the same
 * setting, so saving here is the only write; both sides follow the engine's change.
 */
export class RealAppearance implements AppearanceSource {
  private state: AppearanceState = {
    draft: defaultAppearance,
    committed: defaultAppearance,
    status: 'saved',
    error: null
  }
  private sequence = 0
  private lastAttempt = 0
  private pending = 0
  /** The value a failed save tried to store, for Retry. */
  private failed: AppearancePreferences | null = null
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

  /** Reads the saved value. Startup awaits this so the first paint already has the theme. */
  async load() {
    try {
      const snapshot = await this.readSettings()
      if (snapshot.sequence < this.sequence) return
      this.sequence = snapshot.sequence
      const committed = appearanceFromSetting(snapshot.settings.find((setting) => setting.key === key)?.value)
      this.set({ committed, draft: this.pending ? this.state.draft : committed })
    } catch {
      // Without a store the defaults stay in use; a later save reports the store's error.
    }
  }

  event(event: EngineEvent) {
    const update = event.update
    if (event.sequence <= this.sequence) return
    if (update.kind === 'settingChanged' && update.setting.key === key) this.adopt(event.sequence, update.setting.value)
    else if (update.kind === 'settingRemoved' && update.key === key) this.adopt(event.sequence, undefined)
  }

  read() {
    return this.state
  }

  subscribe(listener: () => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  update(patch: Partial<AppearancePreferences>) {
    this.save({ ...this.state.draft, ...patch })
  }

  retry() {
    this.save(this.failed ?? this.state.draft)
  }

  private async save(draft: AppearancePreferences) {
    const attempt = ++this.lastAttempt
    this.pending = attempt
    this.set({ draft, status: 'saving', error: null })
    let error: string | null = null
    try {
      const receipt = await this.submit({
        kind: 'saveSetting',
        commandId: this.commandId(),
        setting: { key, value: draft }
      })
      if (!receipt.accepted) error = receipt.error ?? 'Appearance could not be saved.'
    } catch (cause) {
      error = cause instanceof Error ? cause.message : String(cause)
    }
    if (attempt !== this.pending) return
    this.pending = 0
    this.failed = error ? draft : null
    // A failed save returns the window to the last saved appearance, which is still in use.
    this.set(error ? { draft: this.state.committed, status: 'error', error } : { status: 'saved', error: null })
  }

  private adopt(sequence: number, value: unknown) {
    this.sequence = sequence
    const committed = appearanceFromSetting(value)
    this.set({ committed, draft: this.pending ? this.state.draft : committed })
  }

  private set(patch: Partial<AppearanceState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }
}
