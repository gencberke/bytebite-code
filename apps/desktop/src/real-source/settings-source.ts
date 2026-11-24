import {
  sameTitleModel,
  type FollowUpBehavior,
  type SettingsDetail,
  type SettingsPatch,
  type SettingsSource,
  type SettingsState,
  type TitleModelSelection
} from '../app-source/settings-source.ts'
import type { Command, CommandReceipt, SettingsSnapshot } from '../generated/contracts'

type Values = Required<
  Pick<
    SettingsState['draft'],
    'autoContinue' | 'detail' | 'titleModel' | 'editor' | 'defaultRuntimeModes' | 'followUpBehavior' | 'fileLinkTarget'
  >
>
const keys = [
  'general.autoContinue',
  'sessionView',
  'titleModel',
  'editor',
  'general.defaultRuntimeMode',
  'general.followUpBehavior',
  'general.fileLinkTarget'
] as const
type Key = (typeof keys)[number]
type Write = { key: Key; revision: number; command: Extract<Command, { kind: 'saveSetting' | 'clearSetting' }> }

const defaults: Values = {
  autoContinue: false,
  titleModel: null,
  editor: 'system',
  defaultRuntimeModes: {},
  followUpBehavior: 'queue',
  fileLinkTarget: 'side-panel',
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

function titleFromSetting(value: unknown): TitleModelSelection | null {
  if (typeof value !== 'object' || value === null) return null
  const selection = value as Partial<TitleModelSelection>
  if (
    typeof selection.providerInstance !== 'string' ||
    !selection.providerInstance.trim() ||
    typeof selection.model !== 'string' ||
    !selection.model.trim() ||
    (selection.effort != null && typeof selection.effort !== 'string')
  )
    return null
  return { providerInstance: selection.providerInstance, model: selection.model, effort: selection.effort ?? null }
}

/** Only string mode ids by provider name; anything else reads as no choice, as the engine does. */
function runtimeModesFromSetting(value: unknown): Record<string, string> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return {}
  return Object.fromEntries(
    Object.entries(value).filter((entry): entry is [string, string] => typeof entry[1] === 'string')
  )
}

function sameRuntimeModes(a: Record<string, string> = {}, b: Record<string, string> = {}) {
  const keys = Object.keys(a)
  return keys.length === Object.keys(b).length && keys.every((key) => a[key] === b[key])
}

/** Steer only when saved as such; anything else, or no value, queues as before the setting existed. */
const followUpFromSetting = (value: unknown): FollowUpBehavior => (value === 'steer' ? 'steer' : 'queue')

function withSetting(values: SettingsState['draft'], key: Key, value: unknown): SettingsState['draft'] {
  switch (key) {
    case 'editor':
      return {
        ...values,
        editor:
          value === undefined ? 'system' : value === 'system' || value === 'vscode' || value === 'cursor' ? value : null
      }
    case 'titleModel':
      return { ...values, titleModel: titleFromSetting(value) }
    case 'sessionView':
      return { ...values, detail: detailFromSetting(value) }
    case 'general.autoContinue':
      return { ...values, autoContinue: value === true }
    case 'general.defaultRuntimeMode':
      return { ...values, defaultRuntimeModes: runtimeModesFromSetting(value) }
    case 'general.followUpBehavior':
      return { ...values, followUpBehavior: followUpFromSetting(value) }
    case 'general.fileLinkTarget':
      return { ...values, fileLinkTarget: value === 'editor' ? 'editor' : 'side-panel' }
  }
}

function sameSetting(key: Key, a: SettingsState['draft'], b: SettingsState['draft']) {
  switch (key) {
    case 'editor':
      return a.editor === b.editor
    case 'titleModel':
      return sameTitleModel(a.titleModel ?? null, b.titleModel ?? null)
    case 'general.autoContinue':
      return a.autoContinue === b.autoContinue
    case 'general.defaultRuntimeMode':
      return sameRuntimeModes(a.defaultRuntimeModes, b.defaultRuntimeModes)
    case 'general.followUpBehavior':
      return a.followUpBehavior === b.followUpBehavior
    case 'general.fileLinkTarget':
      return a.fileLinkTarget === b.fileLinkTarget
    case 'sessionView':
      return (
        a.detail.reasoning === b.detail.reasoning &&
        a.detail.toolCalls === b.detail.toolCalls &&
        a.detail.commandOutput === b.detail.commandOutput
      )
  }
}

function settingValue(key: Key, values: SettingsState['draft']) {
  switch (key) {
    case 'editor':
      return values.editor ?? 'system'
    case 'titleModel':
      return values.titleModel ?? null
    case 'sessionView':
      return values.detail
    case 'general.autoContinue':
      return values.autoContinue
    case 'general.defaultRuntimeMode':
      return values.defaultRuntimeModes ?? {}
    case 'general.followUpBehavior':
      return values.followUpBehavior ?? 'queue'
    case 'general.fileLinkTarget':
      return values.fileLinkTarget ?? 'side-panel'
  }
}

function isKey(key: string): key is Key {
  return (keys as readonly string[]).includes(key)
}

function errorText(error: unknown, fallback: string) {
  return error instanceof Error ? error.message || fallback : typeof error === 'string' && error ? error : fallback
}

/**
 * The engine owns committed preferences. The form holds edits while their writes settle. The settings
 * store feeds its reads and events; after an accepted write this view reads the settings itself,
 * because a receipt carries no settings sequence.
 */
export class RealSettings implements SettingsSource {
  private state: SettingsState = {
    draft: defaults,
    committed: defaults,
    status: 'saved',
    error: null,
    load: { status: 'loading' }
  }
  private readonly listeners = new Set<() => void>()
  private readonly sequence: Record<Key, number> = {
    'general.autoContinue': -1,
    'general.defaultRuntimeMode': -1,
    'general.followUpBehavior': -1,
    'general.fileLinkTarget': -1,
    sessionView: -1,
    titleModel: -1,
    editor: -1
  }
  private readonly edits = new Map<Key, number>()
  // Keep refused drafts out of the write queue until the user edits or retries them.
  private readonly refusals = new Map<Key, { revision: number; error: string }>()
  private revision = 0
  private writing = false
  private closed = false
  // A failed transport can hide an accepted write. Replay the exact command before sending new edits.
  private uncertain?: { write: Write; error: string }
  private readonly submit: (command: Command) => Promise<CommandReceipt>
  private readonly readSettings: () => Promise<SettingsSnapshot>
  private readonly reload: () => void
  private readonly commandId: () => string

  constructor(
    submit: (command: Command) => Promise<CommandReceipt>,
    readSettings: () => Promise<SettingsSnapshot>,
    reload: () => void,
    commandId: () => string
  ) {
    this.submit = submit
    this.readSettings = readSettings
    this.reload = reload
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

  /** A settings read started; a failed earlier read shows as loading again. */
  loading() {
    if (this.closed) return
    if (this.state.load) this.publish({ load: { status: 'loading' } })
  }

  /** The latest settings read arrived. Edits made meanwhile start saving. */
  loaded(snapshot: SettingsSnapshot) {
    if (this.closed) return
    this.applySnapshot(snapshot)
    this.publish({ load: undefined })
    if (!this.uncertain) void this.flush()
  }

  /** The latest settings read failed; Retry reads again. */
  loadFailed(error: unknown) {
    if (!this.closed)
      this.publish({ load: { status: 'error', error: errorText(error, 'Settings could not be read.') } })
  }

  /** A change of any setting; `undefined` is its removal. Keys this form does not own are ignored. */
  setting(key: string, sequence: number, value: unknown) {
    if (this.closed || !isKey(key)) return
    const next = this.adopt(this.state, key, value, sequence)
    if (next !== this.state) this.publish(next)
  }

  update(patch: SettingsPatch) {
    if (this.closed || this.state.load) return
    const previous = this.state.draft
    const draft: Values = {
      autoContinue: patch.autoContinue ?? previous.autoContinue,
      editor: patch.editor === undefined ? (previous.editor === undefined ? 'system' : previous.editor) : patch.editor,
      titleModel: patch.titleModel === undefined ? (previous.titleModel ?? null) : patch.titleModel,
      defaultRuntimeModes: patch.defaultRuntimeModes ?? previous.defaultRuntimeModes ?? {},
      followUpBehavior: patch.followUpBehavior ?? previous.followUpBehavior ?? 'queue',
      fileLinkTarget: patch.fileLinkTarget ?? previous.fileLinkTarget ?? 'side-panel',
      detail: { ...previous.detail, ...patch.detail }
    }
    let edited = false
    for (const key of keys) {
      if (sameSetting(key, draft, previous)) continue
      this.refusals.delete(key)
      this.edits.set(key, ++this.revision)
      edited = true
    }
    if (!edited) return
    this.publish({ draft, ...this.saveFeedback(this.writing) })
    if (!this.uncertain) void this.flush()
  }

  retry() {
    if (this.state.load?.status === 'error') this.reload()
    else if (this.state.status === 'error') {
      for (const [key, { revision }] of this.refusals) this.edits.set(key, revision)
      void this.flush()
    }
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
    return {
      ...state,
      committed: next,
      draft: this.edits.has(key) || this.refusals.has(key) ? draft : withSetting(draft, key, value)
    }
  }

  private publish(patch: Partial<SettingsState>) {
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  private saveFeedback(saving: boolean): Pick<SettingsState, 'status' | 'error'> {
    const errors = new Set(Array.from(this.refusals.values(), ({ error }) => error))
    if (this.uncertain) errors.add(this.uncertain.error)
    return { status: errors.size ? 'error' : saving ? 'saving' : 'saved', error: [...errors].join(' ') || null }
  }

  private nextWrite(): Write | undefined {
    if (this.uncertain) return this.uncertain.write
    for (const [key, revision] of this.edits) {
      if (sameSetting(key, this.state.draft, this.state.committed)) {
        this.edits.delete(key)
        this.refusals.delete(key)
        continue
      }
      const value = settingValue(key, this.state.draft)
      const commandId = this.commandId()
      return {
        key,
        revision,
        command:
          key === 'titleModel' && value === null
            ? { kind: 'clearSetting', commandId, key }
            : { kind: 'saveSetting', commandId, setting: { key, value } }
      }
    }
  }

  private async flush() {
    if (this.closed || this.state.load || this.writing) return
    this.writing = true
    try {
      for (let write = this.nextWrite(); write && !this.closed; write = this.nextWrite()) {
        const { key, revision, command } = write
        this.uncertain = undefined
        this.refusals.delete(key)
        this.publish(this.saveFeedback(true))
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
          this.uncertain = { write, error: errorText(error, 'Settings could not be saved.') }
          return
        }
        if (this.edits.get(key) === revision) {
          this.edits.delete(key)
          if (receipt.accepted) {
            this.publish({ draft: withSetting(this.state.draft, key, settingValue(key, this.state.committed)) })
          } else {
            this.refusals.set(key, { revision, error: receipt.error || 'Settings could not be saved.' })
          }
        }
        if (this.state.load) break
      }
    } finally {
      this.writing = false
      if (!this.closed) this.publish(this.saveFeedback(false))
    }
  }
}
