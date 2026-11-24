import type { FileLinkTarget } from './file-link-settings'

export type TitleChoiceView = { id: string; label: string }
/** One provider's starting permissions: its own runtime modes, and the one new sessions start in. */
export type DefaultPermissionsView = { provider: string; selected: string; choices: { value: string; label: string }[] }
export type ApplicationSettingsView = {
  keepRunning?: boolean
  autoContinue: boolean
  /** What Enter does while a Turn works. */
  followUpBehavior?: 'queue' | 'steer'
  fileLinkTarget?: FileLinkTarget
  editor?: 'system' | 'vscode' | 'cursor' | null
  defaultPermissions?: DefaultPermissionsView[]
  title?: { selected: string; choices: TitleChoiceView[]; effort: string | null; efforts: string[]; notice?: string }
  save: { status: 'saved' | 'saving' | 'error' | 'loading' | 'read-error'; error?: string }
}
export type ErrorLogView = {
  status: 'closed' | 'loading' | 'ready' | 'error'
  path: string
  content: string
  warning?: string
  error?: string
}
