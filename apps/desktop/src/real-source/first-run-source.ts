import type { FirstRunEntry, FirstRunSource } from '../app-source/first-run-source.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

/** The settings key that records a finished first run. */
export const firstRunKey = 'firstRun.completed'

/**
 * Acceptance builds start every case on an empty store, so their cases skip the first run unless
 * one opts in first. The opt-in lives in session storage: it survives the case's reload but never
 * reaches disk, where every acceptance run would share it. A package build compiles this away.
 */
function skippedForAcceptance() {
  return (
    import.meta.env?.VITE_BYTEBITE_CODE_ACCEPTANCE === '1' &&
    globalThis.sessionStorage?.getItem('__BYTEBITE_CODE_FIRST_RUN__') !== '1'
  )
}

/** The first-run flag in the engine's settings store, fed by the settings store. */
export class RealFirstRun implements FirstRunSource {
  private completed: boolean | undefined
  private entry: FirstRunEntry | undefined
  private sequence = 0
  private readonly listeners = new Set<() => void>()
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly commandId: () => string

  constructor(submit: (command: Command) => Promise<CommandReceipt>, commandId: () => string) {
    this.submit = submit
    this.commandId = commandId
  }

  snapshot(snapshot: SettingsSnapshot) {
    if (snapshot.sequence < this.sequence || this.completed) return
    this.sequence = snapshot.sequence
    this.set(snapshot.settings.find((setting) => setting.key === firstRunKey)?.value === true)
  }

  setting(sequence: number, value: unknown) {
    if (sequence <= this.sequence || this.completed) return
    this.sequence = sequence
    this.set(value === true)
  }

  read() {
    return skippedForAcceptance() ? true : this.completed
  }

  subscribe(listener: () => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  async complete(then?: FirstRunEntry) {
    let error: string | undefined
    // The saved setting's event can arrive before the receipt and open the app at once, so the
    // chosen page is known first; a refusal takes it back.
    this.entry = then
    try {
      const receipt = await this.submit({
        kind: 'saveSetting',
        commandId: this.commandId(),
        setting: { key: firstRunKey, value: true }
      })
      if (!receipt.accepted) error = receipt.error ?? 'The setting was not saved.'
    } catch (failure) {
      error = failure instanceof Error ? failure.message : String(failure)
    }
    if (error) {
      this.entry = undefined
      return error
    }
    if (!this.completed) this.set(true)
    return undefined
  }

  readEntry() {
    return this.entry
  }

  private set(completed: boolean) {
    this.completed = completed
    for (const listener of this.listeners) listener()
  }
}
