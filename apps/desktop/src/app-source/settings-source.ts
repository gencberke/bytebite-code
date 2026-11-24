import type { SessionViewPreferences } from '../generated/contracts'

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
export type SettingsValues = {
  autoContinue: boolean
  keepRunning?: boolean
  detail: SettingsDetail
  /** Absent until supported. Null is a supported title setting without a selection. */
  titleModel?: TitleModelSelection | null
  /** Null represents an unrecognized persisted editor and prompts for a replacement. */
  editor?: EditorPreference | null
  fileLinkTarget?: FileLinkTarget
  /** The runtime mode new drafts start in, by provider name (GEN-222); a missing provider uses its default. */
  defaultRuntimeModes?: Record<string, string>
  /** Absent until supported; Mod+Enter does the other one for a single message. */
  followUpBehavior?: FollowUpBehavior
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
