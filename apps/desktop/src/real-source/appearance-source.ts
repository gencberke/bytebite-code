import {
  appearanceFromSetting,
  defaultAppearance,
  type AppearanceSource,
  type AppearanceState
} from '../app-source/appearance-source.ts'
import type { AppearancePreferences, Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The settings key shared with the host (`APPEARANCE_SETTING_KEY` in the contracts). */
export const appearanceKey = 'appearance'
const key = appearanceKey

/**
 * Appearance in the engine's settings store, fed by the settings store's reads and events. The host
 * applies the window material from the same setting, so saving here is the only write; both sides
 * follow the engine's change.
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
  private saveQueue = Promise.resolve()
  /** The value a failed save tried to store, for Retry. */
  private failed: AppearancePreferences | null = null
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
    this.sequence = snapshot.sequence
    const committed = appearanceFromSetting(snapshot.settings.find((setting) => setting.key === key)?.value)
    this.set({ committed, draft: this.pending ? this.state.draft : committed })
  }

  /** A change of the appearance setting; `undefined` is its removal. */
  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence) return
    this.adopt(sequence, value)
  }

  read() {
    return this.state
  }

  subscribe(listener: () => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  update(patch: Partial<AppearancePreferences>) {
    return this.save({ ...this.state.draft, ...patch })
  }

  retry() {
    return this.save(this.failed ?? this.state.draft)
  }

  private save(draft: AppearancePreferences) {
    const attempt = ++this.lastAttempt
    this.pending = attempt
    const save = this.saveQueue.then(() => this.persist(attempt, draft))
    this.saveQueue = save.catch(() => undefined)
    this.set({ draft, status: 'saving', error: null })
    return save
  }

  private async persist(attempt: number, draft: AppearancePreferences) {
    // A later choice takes this one's place, so dragging a color saves where it lands.
    if (attempt !== this.pending) return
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
