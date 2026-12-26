import type { FileLinkTarget } from './file-link-settings'
import type { IdleCompactionView } from './compaction-setting'
import type { SidebarSettingsValue } from './settings-sections'

export type TitleChoiceView = { id: string; label: string; disabled?: boolean }
/** The permissions every new session starts in; `provider` leaves each provider in its own default. */
export type DefaultPermissionView = 'provider' | 'read-only' | 'approval-required' | 'auto' | 'full-access'
export type ApplicationSettingsView = {
  /** The sidebar view, where the app can save it; the view button's right-click chooses the Activity groups. */
  sidebar?: SidebarSettingsValue
  keepRunning?: boolean
  autoContinue: boolean
  /** Resume after usage limits (GEN-72); absent where the app cannot save it. */
  autoResumeLimited?: boolean
  /** What Enter does while a Turn works. */
  followUpBehavior?: 'queue' | 'steer'
  /** Compact idle sessions (GEN-73); absent where the app cannot save it. */
  idleCompaction?: IdleCompactionView
  fileLinkTarget?: FileLinkTarget
  editor?: 'system' | 'vscode' | 'cursor' | null
  defaultPermission?: DefaultPermissionView
  /** What each provider starts in for each choice, from its own modes: "Codex: Read only · Claude: Ask". */
  permissionModes?: Partial<Record<DefaultPermissionView, string>>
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
