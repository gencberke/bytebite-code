import {
  sameTitleModel,
  type FollowUpBehavior,
  type IdleCompaction,
  type SettingsDetail,
  type SettingsPatch,
  type SettingsSource,
  type SettingsState,
  type TitleModelSelection
} from '../app-source/settings-source.ts'
import type { Command, CommandReceipt, PermissionLevel, SettingsSnapshot } from '../generated/contracts'

type Values = Required<
  Pick<
    SettingsState['draft'],
    | 'autoContinue'
    | 'keepRunning'
    | 'autoResumeLimited'
    | 'detail'
    | 'titleModel'
    | 'editor'
    | 'defaultPermission'
    | 'followUpBehavior'
    | 'idleCompaction'
    | 'fileLinkTarget'
  >
>
const keys = [
  'general.autoContinue',
  // Read by the host at each window close (`KEEP_RUNNING_KEY` in window_close.rs).
  'general.keepRunning',
  // Read by the engine as each Turn settles at a usage limit (`AUTO_RESUME_LIMITED_SETTING_KEY`).
  'general.autoResumeLimited',
  'sessionView',
  'titleModel',
  'editor',
  'general.defaultRuntimeMode',
  'general.followUpBehavior',
  // Read by the engine as it arms its idle wakes and at each Send (`IDLE_COMPACTION_SETTING_KEY`).
  'general.idleCompaction',
  'general.fileLinkTarget'
] as const
type Key = (typeof keys)[number]
type Write = { key: Key; revision: number; command: Extract<Command, { kind: 'saveSetting' | 'clearSetting' }> }
/**
 * The host applies these on its own, so the switch must say what the next window close does: after a
 * failed write it shows the saved value again, and Retry sends the refused choice once more.
 */
const showsSavedOnFailure: ReadonlySet<Key> = new Set(['general.keepRunning'])

const defaults: Values = {
  autoContinue: false,
  // Proposed default (window-close-and-quit spec): work continues when the last window closes.
  keepRunning: true,
  autoResumeLimited: false,
  titleModel: null,
  editor: 'system',
  defaultPermission: null,
  followUpBehavior: 'queue',
  idleCompaction: 'beforeCacheExpires',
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

const permissionLevels: readonly PermissionLevel[] = ['read-only', 'approval-required', 'auto', 'full-access']

/** One level of the ladder; anything else, such as the earlier per-provider object, reads as no choice, as the engine does. */
const permissionFromSetting = (value: unknown): PermissionLevel | null =>
  value === 'auto-accept-edits' ? 'approval-required' : (permissionLevels.find((level) => level === value) ?? null)

/** Steer only when saved as such; anything else, or no value, queues as before the setting existed. */
const followUpFromSetting = (value: unknown): FollowUpBehavior => (value === 'steer' ? 'steer' : 'queue')

/** As the engine reads it: anything unknown, or no value, is While you're away. */
const idleCompactionFromSetting = (value: unknown): IdleCompaction =>
  value === 'onReturn' || value === 'off' ? value : 'beforeCacheExpires'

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
    case 'general.keepRunning':
      return { ...values, keepRunning: value !== false }
    case 'general.autoResumeLimited':
      return { ...values, autoResumeLimited: value === true }
    case 'general.defaultRuntimeMode':
      return { ...values, defaultPermission: permissionFromSetting(value) }
    case 'general.followUpBehavior':
      return { ...values, followUpBehavior: followUpFromSetting(value) }
    case 'general.idleCompaction':
      return { ...values, idleCompaction: idleCompactionFromSetting(value) }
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
    case 'general.keepRunning':
      return a.keepRunning === b.keepRunning
    case 'general.autoResumeLimited':
      return (a.autoResumeLimited ?? false) === (b.autoResumeLimited ?? false)
    case 'general.defaultRuntimeMode':
      return (a.defaultPermission ?? null) === (b.defaultPermission ?? null)
    case 'general.followUpBehavior':
      return a.followUpBehavior === b.followUpBehavior
    case 'general.idleCompaction':
      return a.idleCompaction === b.idleCompaction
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
    case 'general.keepRunning':
      return values.keepRunning ?? true
    case 'general.autoResumeLimited':
      return values.autoResumeLimited ?? false
    case 'general.defaultRuntimeMode':
      return values.defaultPermission ?? null
    case 'general.followUpBehavior':
      return values.followUpBehavior ?? 'queue'
    case 'general.idleCompaction':
      return values.idleCompaction ?? 'beforeCacheExpires'
    case 'general.fileLinkTarget':
      return values.fileLinkTarget ?? 'side-panel'
  }
}

/** The setting value a write sends; a cleared setting is null. */
const sentValue = (command: Write['command']) => (command.kind === 'saveSetting' ? command.setting.value : null)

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
    'general.keepRunning': -1,
    'general.autoResumeLimited': -1,
    'general.defaultRuntimeMode': -1,
    'general.followUpBehavior': -1,
    'general.idleCompaction': -1,
    'general.fileLinkTarget': -1,
    sessionView: -1,
    titleModel: -1,
    editor: -1
  }
  private readonly edits = new Map<Key, number>()
  // Keep refused drafts out of the write queue until the user edits or retries them.
  private readonly refusals = new Map<Key, { revision: number; error: string }>()
  // Refused choices the form no longer shows (`showsSavedOnFailure`); Retry shows and sends them again.
  private readonly withdrawn = new Map<Key, { revision: number; error: string; value: unknown }>()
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
      keepRunning: patch.keepRunning ?? previous.keepRunning ?? true,
      autoResumeLimited: patch.autoResumeLimited ?? previous.autoResumeLimited ?? false,
      editor: patch.editor === undefined ? (previous.editor === undefined ? 'system' : previous.editor) : patch.editor,
      titleModel: patch.titleModel === undefined ? (previous.titleModel ?? null) : patch.titleModel,
      defaultPermission:
        patch.defaultPermission === undefined ? (previous.defaultPermission ?? null) : patch.defaultPermission,
      followUpBehavior: patch.followUpBehavior ?? previous.followUpBehavior ?? 'queue',
      idleCompaction: patch.idleCompaction ?? previous.idleCompaction ?? 'beforeCacheExpires',
      fileLinkTarget: patch.fileLinkTarget ?? previous.fileLinkTarget ?? 'side-panel',
      detail: { ...previous.detail, ...patch.detail }
    }
    let edited = false
    let switched = false
    for (const key of keys) {
      if (sameSetting(key, draft, previous)) continue
      this.refusals.delete(key)
      this.withdrawn.delete(key)
      this.edits.set(key, ++this.revision)
      edited = true
      if (showsSavedOnFailure.has(key)) switched = true
    }
    if (!edited) return
    this.publish({ draft, ...this.saveFeedback(this.writing) })
    // A switch never shows a choice it has not sent: changing it while a lost write waits sends
    // that write again first, as Retry does, then the new choice.
    if (!this.uncertain || switched) void this.flush()
  }

  retry() {
    if (this.state.load?.status === 'error') this.reload()
    else if (this.state.status === 'error') {
      for (const [key, { revision }] of this.refusals) this.edits.set(key, revision)
      let draft = this.state.draft
      for (const [key, { revision, value }] of this.withdrawn) {
        draft = withSetting(draft, key, value)
        this.edits.set(key, revision)
      }
      this.withdrawn.clear()
      if (draft !== this.state.draft) this.publish({ draft })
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
    const errors = new Set(Array.from([...this.refusals.values(), ...this.withdrawn.values()], ({ error }) => error))
    if (this.uncertain) errors.add(this.uncertain.error)
    return { status: errors.size ? 'error' : saving ? 'saving' : 'saved', error: [...errors].join(' ') || null }
  }

  private showSaved(key: Key) {
    this.publish({ draft: withSetting(this.state.draft, key, settingValue(key, this.state.committed)) })
  }

  /**
   * The edit a write's outcome answers: its own, or for a switch a later edit that chose the same
   * value again (such as turning it back on while its lost write waited).
   */
  private answeredEdit({ key, revision, command }: Write): number | undefined {
    const current = this.edits.get(key)
    if (current === revision) return current
    if (current === undefined || !showsSavedOnFailure.has(key)) return undefined
    return sameSetting(key, withSetting(this.state.draft, key, sentValue(command)), this.state.draft)
      ? current
      : undefined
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
          (key === 'titleModel' || key === 'general.defaultRuntimeMode') && value === null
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
          const failure = errorText(error, 'Settings could not be saved.')
          this.uncertain = { write, error: failure }
          // Retry replays this write; until then a switch shows the value last read. A switch's
          // other unsent choice waits for Retry as a refused one does.
          const answered = this.answeredEdit(write)
          for (const [pending, current] of [...this.edits]) {
            if (!showsSavedOnFailure.has(pending)) continue
            if (pending !== key || current !== answered) {
              this.withdrawn.set(pending, {
                revision: current,
                error: failure,
                value: settingValue(pending, this.state.draft)
              })
              this.edits.delete(pending)
            } else this.edits.set(key, revision) // the replay answers this edit once the switch shows the saved value
            this.showSaved(pending)
          }
          return
        }
        const answered = this.answeredEdit(write)
        if (answered !== undefined) {
          this.edits.delete(key)
          if (receipt.accepted) {
            this.showSaved(key)
          } else {
            const error = receipt.error || 'Settings could not be saved.'
            if (showsSavedOnFailure.has(key)) {
              // The switch may already show the saved value after a lost attempt; Retry sends what was refused.
              this.withdrawn.set(key, { revision: answered, error, value: sentValue(command) })
              this.showSaved(key)
            } else this.refusals.set(key, { revision, error })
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
