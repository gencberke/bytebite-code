import type { PermissionLevel, SessionViewPreferences } from '../generated/contracts'

export type SettingsDetail = SessionViewPreferences
export type TitleModelSelection = { providerInstance: string; model: string; effort: string | null }
export function sameTitleModel(a: TitleModelSelection | null, b: TitleModelSelection | null) {
  return (
    a === b || (!!a && !!b && a.providerInstance === b.providerInstance && a.model === b.model && a.effort === b.effort)
  )
}

export type FileLinkTarget = 'side-panel' | 'editor'
export type EditorPreference = 'vscode' | 'cursor' | 'system'
/** What Enter does while a Turn works: queue the message as the next Turn, or steer the running one. */
export type FollowUpBehavior = 'queue' | 'steer'
/** When the app compacts an idle Session over 200,000 tokens (GEN-73). */
export type IdleCompaction = 'onReturn' | 'beforeCacheExpires' | 'off'
export type SettingsValues = {
  autoContinue: boolean
  keepRunning?: boolean
  /** Arm every new usage-limit stop to resume once at its reset (GEN-72); absent until supported. */
  autoResumeLimited?: boolean
  detail: SettingsDetail
  /** Absent until supported. Null is a supported title setting without a selection. */
  titleModel?: TitleModelSelection | null
  /** Null represents an unrecognized persisted editor and prompts for a replacement. */
  editor?: EditorPreference | null
  fileLinkTarget?: FileLinkTarget
  /**
   * The permissions new drafts start in, for every provider (GEN-222): each starts in its own mode
   * at that level. Null leaves each provider in its own default.
   */
  defaultPermission?: PermissionLevel | null
  /** Absent until supported; Mod+Enter does the other one for a single message. */
  followUpBehavior?: FollowUpBehavior
  /** Compact idle sessions (GEN-73); absent until supported. */
  idleCompaction?: IdleCompaction
}
export type SettingsPatch = Partial<Omit<SettingsValues, 'detail' | 'editor'>> & {
  detail?: Partial<SettingsDetail>
  editor?: EditorPreference
}
export type SettingsState = {
  draft: SettingsValues
  committed: SettingsValues
  status: 'saved' | 'saving' | 'error'
  error: string | null
  load?: { status: 'loading' } | { status: 'error'; error: string }
}

export interface SettingsSource {
  read(): SettingsState
  subscribe(listener: () => void): () => void
  update(patch: SettingsPatch): void
  retry(): void
  close(): void
}
