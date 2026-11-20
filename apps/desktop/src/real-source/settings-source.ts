import type { SettingsDetail, SettingsPatch, SettingsSource, SettingsState } from '../app-source/settings-source.ts'
import type { Command, CommandReceipt, EngineEvent, SettingsSnapshot } from '../generated/contracts'

type Values = Pick<SettingsState['draft'], 'autoContinue' | 'detail'>
const keys = ['general.autoContinue', 'sessionView'] as const
type Key = (typeof keys)[number]
type Write = { key: Key; revision: number; command: Extract<Command, { kind: 'saveSetting' }> }

const defaults: Values = {
  autoContinue: false,
  detail: { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' }
}

function detailFromSetting(value: unknown): SettingsDetail {
  if (typeof value !== 'object' || value === null) return defaults.detail
  const detail = value as Partial<SettingsDetail>
  return {
    reasoning: detail.reasoning === 'open' || detail.reasoning === 'hidden' ? detail.reasoning : 'folded',
    toolCalls: detail.toolCalls === 'open' ? 'open' : 'folded',
    commandOutput: detail.commandOutput === 'open' ? 'open' : 'folded'
  }
}

function withSetting(values: Values, key: Key, value: unknown): Values {
  return key === 'sessionView'
    ? { ...values, detail: detailFromSetting(value) }
    : { ...values, autoContinue: value === true }
}

function sameSetting(key: Key, a: Values, b: Values) {
  return key === 'general.autoContinue'
    ? a.autoContinue === b.autoContinue
    : a.detail.reasoning === b.detail.reasoning &&
        a.detail.toolCalls === b.detail.toolCalls &&
        a.detail.commandOutput === b.detail.commandOutput
}

function settingValue(key: Key, values: Values) {
  return key === 'sessionView' ? values.detail : values.autoContinue
}

function errorText(error: unknown, fallback: string) {
  return error instanceof Error ? error.message || fallback : typeof error === 'string' && error ? error : fallback
}

/** The engine owns committed preferences. The form holds edits while their writes settle. */
export class RealSettings implements SettingsSource {
  private state: SettingsState = {
    draft: defaults,
    committed: defaults,
    status: 'saved',
    error: null,
    load: { status: 'loading' }
  }
  private readonly listeners = new Set<() => void>()
  private readonly sequence: Record<Key, number> = { 'general.autoContinue': -1, sessionView: -1 }
  private readonly edits = new Map<Key, number>()
  private revision = 0
  private loadGeneration = 0
  private writing = false
  private closed = false
  // A failed transport can hide an accepted write. Replay the exact command before sending new edits.
  private uncertain?: Write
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

  read = () => this.state

  subscribe(listener: () => void) {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  close() {
    this.closed = true
    this.listeners.clear()
  }

  async load() {
    if (this.closed) return
    const generation = ++this.loadGeneration
    if (this.state.load) this.publish({ load: { status: 'loading' } })
    try {
      const snapshot = await this.readSettings()
      if (this.closed || generation !== this.loadGeneration) return
      this.applySnapshot(snapshot)
      this.publish({ load: undefined })
      if (this.state.status !== 'error') void this.flush()
    } catch (error) {
      if (!this.closed && generation === this.loadGeneration)
        this.publish({ load: { status: 'error', error: errorText(error, 'Settings could not be read.') } })
    }
  }

  event(event: EngineEvent) {
    if (this.closed) return
    const update = event.update
    if (update.kind !== 'settingChanged' && update.kind !== 'settingRemoved') return
    const key = update.kind === 'settingChanged' ? update.setting.key : update.key
    if (key !== 'general.autoContinue' && key !== 'sessionView') return
    const next = this.adopt(
      this.state,
      key,
      update.kind === 'settingChanged' ? update.setting.value : undefined,
      event.sequence
    )
    if (next !== this.state) this.publish(next)
  }

  update(patch: SettingsPatch) {
    if (this.closed || this.state.load) return
    const previous = this.state.draft
    const draft: Values = {
      autoContinue: patch.autoContinue ?? previous.autoContinue,
      detail: { ...previous.detail, ...patch.detail }
    }
    let edited = false
    for (const key of keys) {
      if (sameSetting(key, draft, previous)) continue
      this.edits.set(key, ++this.revision)
      edited = true
    }
    if (!edited) return
    this.publish({ draft })
    if (!this.uncertain) void this.flush()
  }

  retry() {
    if (this.state.load?.status === 'error') void this.load()
    else if (this.state.status === 'error') void this.flush()
  }

  private applySnapshot(snapshot: SettingsSnapshot) {
    const next = keys.reduce(
      (state, key) =>
        this.adopt(state, key, snapshot.settings.find((setting) => setting.key === key)?.value, snapshot.sequence),
      this.state
    )
    if (next !== this.state) this.publish(next)
  }

  private adopt(state: SettingsState, key: Key, value: unknown, sequence: number): SettingsState {
    if (sequence <= this.sequence[key]) return state
    this.sequence[key] = sequence
    const { committed, draft } = state
    const next = withSetting(committed, key, value)
    if (sameSetting(key, committed, next)) return state
    return { ...state, committed: next, draft: this.edits.has(key) ? draft : withSetting(draft, key, value) }
  }

  private publish(patch: Partial<SettingsState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  private nextWrite(): Write | undefined {
    if (this.uncertain) return this.uncertain
    for (const [key, revision] of this.edits) {
      if (sameSetting(key, this.state.draft, this.state.committed)) {
        this.edits.delete(key)
        continue
      }
      return {
        key,
        revision,
        command: {
          kind: 'saveSetting',
          commandId: this.commandId(),
          setting: { key, value: settingValue(key, this.state.draft) }
        }
      }
    }
  }

  private async flush() {
    if (this.closed || this.state.load || this.writing) return
    this.writing = true
    try {
      let write = this.nextWrite()
      if (write) this.publish({ status: 'saving', error: null })
      while (write && !this.closed) {
        const { key, revision, command } = write
        let receipt: CommandReceipt
        try {
          receipt = await this.submit(command)
          if (this.closed) return
          // A receipt carries no settings sequence, and an accepted no-op need not emit an event.
          if (receipt.accepted) {
            const snapshot = await this.readSettings()
            if (this.closed) return
            this.applySnapshot(snapshot)
          }
        } catch (error) {
          if (this.closed) return
          this.uncertain = write
          this.publish({ status: 'error', error: errorText(error, 'Settings could not be saved.') })
          return
        }
        this.uncertain = undefined
        if (this.edits.get(key) === revision) {
          if (!receipt.accepted) {
            this.publish({ status: 'error', error: receipt.error ?? 'Settings could not be saved.' })
            return
          }
          this.edits.delete(key)
          this.publish({ draft: withSetting(this.state.draft, key, settingValue(key, this.state.committed)) })
        }
        if (this.state.load) break
        write = this.nextWrite()
      }
      if (!this.closed) this.publish({ status: 'saved', error: null })
    } finally {
      this.writing = false
      if (this.edits.size && this.state.status === 'saved') void this.flush()
    }
  }
}
