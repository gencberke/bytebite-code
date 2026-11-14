// Provisional mock settings; real persistence and provider validation are separate work.
export type SettingsDetail = {
  reasoning: 'hidden' | 'folded' | 'open'
  toolCalls: 'folded' | 'open'
  commandOutput: 'folded' | 'open'
}
export type TitleModelSelection = { providerInstance: string; model: string; effort: string | null }
export type EditorPreference = 'vscode' | 'cursor' | 'system'
export type SettingsValues = {
  autoContinue: boolean
  keepRunning: boolean
  detail: SettingsDetail
  titleModel: TitleModelSelection
  editor: EditorPreference
}
export type SettingsPatch = Partial<Omit<SettingsValues, 'detail'>> & { detail?: Partial<SettingsDetail> }
export type SettingsState = {
  draft: SettingsValues
  committed: SettingsValues
  status: 'saved' | 'saving' | 'error'
  error: string | null
}

export interface SettingsSource {
  read(): SettingsState
  subscribe(listener: () => void): () => void
  update(patch: SettingsPatch): void
  retry(): void
  restart(): void
  close(): void
}
