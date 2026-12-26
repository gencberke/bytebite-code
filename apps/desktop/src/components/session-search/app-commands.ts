import { supportsWindowTransparency } from '@/lib/desktop-platform'
import {
  sessionMenuEntries,
  type SessionMenuActions,
  type SessionMenuView
} from '@/components/session-list/session-menu'
import { settingsDestinations } from '@/components/settings/settings-destinations'
import type { SettingsPageId } from '@/components/settings/settings-view'
import {
  BellIcon,
  ColorThemeIcon,
  CompareIcon,
  ComposeEditSquareIcon,
  FileDocumentIcon,
  FolderIcon,
  FolderPlusIcon,
  FoldersIcon,
  GridIcon,
  MoonIcon,
  PulseIcon,
  QuestionMarkCircleIcon,
  SearchIcon,
  SettingsIcon,
  SidebarFloatingLeftIcon,
  StopCircleIcon,
  SunIcon
} from '@/components/ui/icons'
import type { PaletteCommand } from './palette-commands'

/** What the window can do now. An action that is absent is not offered. */
export type AppCommandActions = {
  dashboard?: () => void
  newSession?: () => void
  projects: { id: string; name: string; newSession: () => void }[]
  addProject?: () => void
  /** The next Session that waits for the user, when there is one. */
  waiting?: { title: string; open: () => void }
  /** The open Session: its row's menu, and what only the open one has. */
  session?: {
    title: string
    menu?: { view: SessionMenuView; actions: SessionMenuActions }
    stop?: () => void
    find?: () => void
    toggleChanges?: () => void
    showFiles?: () => void
  }
  settings?: { pages: SettingsPageId[]; open: (page?: SettingsPageId) => void }
  theme?: { current: 'system' | 'light' | 'dark'; choose: (mode: 'system' | 'light' | 'dark') => void }
  sidebar: { toggle: () => void; showProjects?: () => void; showActivity?: () => void }
  showShortcuts: () => void
}

const themes = [
  { mode: 'light', label: 'Use the light theme', icon: SunIcon },
  { mode: 'dark', label: 'Use the dark theme', icon: MoonIcon },
  { mode: 'system', label: 'Match the system theme', icon: ColorThemeIcon }
] as const

const providerKeywords = 'codex claude antigravity agy opencode'

/** What a reader may type for a page besides its name. */
const settingsKeywords: Partial<Record<SettingsPageId, string>> = {
  appearance: `theme color dark light font text size motion contrast${supportsWindowTransparency ? ' transparency' : ''}`,
  scene: 'appearance animation ocean orbit background drawing own',
  notifications: 'alerts sound',
  remote: 'environment connect computer device account pair shell terminal transfer',
  dashboard: 'layout balanced overview priorities reading chat focus model effort automatic recap interval',
  general: 'sidebar editor file links updates beta changelog diagnostics logs',
  sessions: 'worktree title follow-up compaction permissions queue steer resume continue',
  'session-view': 'tool calls thinking timeline',
  providers: `account sign in login install update ${providerKeywords}`,
  usage: `limits tokens cost ${providerKeywords}`
}

/** The app's actions for the ⌘K palette, in the order a blank query and an equal match list them. */
export function appCommands(actions: AppCommandActions): PaletteCommand[] {
  const { waiting, session, settings, theme, sidebar } = actions
  const list: (PaletteCommand | false | undefined)[] = [
    waiting && {
      id: 'next-waiting',
      label: 'Go to the next session that needs you',
      detail: waiting.title,
      icon: BellIcon,
      keywords: 'waiting approval question attention',
      shortcut: 'next-waiting',
      suggested: true,
      run: waiting.open
    },
    actions.newSession && {
      id: 'new-session',
      label: 'New session',
      icon: ComposeEditSquareIcon,
      keywords: 'start chat create',
      shortcut: 'new-session',
      suggested: true,
      run: actions.newSession
    },
    actions.dashboard && {
      id: 'dashboard',
      label: 'Dashboard',
      icon: GridIcon,
      keywords: 'overview recap usage',
      shortcut: 'dashboard',
      run: actions.dashboard
    },
    ...actions.projects.map((project) => ({
      id: `new-session:${project.id}`,
      label: `New session in ${project.name}`,
      icon: FolderIcon,
      keywords: 'start chat create project',
      run: project.newSession
    })),
    actions.addProject && {
      id: 'add-project',
      label: 'Add project',
      icon: FolderPlusIcon,
      keywords: 'open folder repository',
      suggested: true,
      run: actions.addProject
    },
    session?.stop && {
      id: 'stop-turn',
      label: 'Stop the running turn',
      detail: session.title,
      icon: StopCircleIcon,
      keywords: 'cancel interrupt',
      shortcut: 'stop-turn',
      run: session.stop
    },
    session?.find && {
      id: 'find',
      label: 'Find in session',
      detail: session.title,
      icon: SearchIcon,
      keywords: 'search text',
      shortcut: 'find-in-session',
      movesFocus: true,
      run: session.find
    },
    session?.toggleChanges && {
      id: 'changes',
      label: 'Show or hide changes',
      icon: CompareIcon,
      keywords: 'diff git panel toggle',
      shortcut: 'toggle-changes',
      run: session.toggleChanges
    },
    session?.showFiles && {
      id: 'files',
      label: 'Browse files',
      icon: FileDocumentIcon,
      keywords: 'open file panel explorer',
      run: session.showFiles
    },
    ...(session?.menu
      ? sessionMenuEntries(session.menu.view, session.menu.actions).map((entry) => ({
          id: `session:${entry.label}`,
          label: entry.label,
          detail: session.title,
          icon: entry.icon,
          keywords: 'session',
          // Rename edits the row and Delete asks first; each takes focus itself.
          movesFocus: entry.label === 'Rename' || entry.destructive,
          run: entry.onSelect
        }))
      : []),
    settings && {
      id: 'settings',
      label: 'Settings',
      icon: SettingsIcon,
      keywords: 'preferences options',
      shortcut: 'open-settings',
      suggested: true,
      movesFocus: true,
      run: () => settings.open()
    },
    ...settingsDestinations
      .filter(({ id }) => settings?.pages.includes(id))
      .map(({ id, label, icon }) => ({
        id: `settings:${id}`,
        label,
        detail: 'Settings',
        icon,
        keywords: `settings ${settingsKeywords[id] ?? ''}`,
        movesFocus: true,
        run: () => settings!.open(id)
      })),
    ...themes
      .filter(({ mode }) => theme && theme.current !== mode)
      .map(({ mode, label, icon }) => ({
        id: `theme:${mode}`,
        label,
        icon,
        keywords: 'appearance mode color',
        run: () => theme!.choose(mode)
      })),
    {
      id: 'toggle-sidebar',
      label: 'Show or hide the sidebar',
      icon: SidebarFloatingLeftIcon,
      keywords: 'toggle collapse',
      shortcut: 'toggle-sidebar',
      run: sidebar.toggle
    },
    sidebar.showProjects && {
      id: 'projects-view',
      label: 'Projects view',
      detail: 'Sidebar',
      icon: FoldersIcon,
      keywords: 'sidebar',
      shortcut: 'projects-view',
      run: sidebar.showProjects
    },
    sidebar.showActivity && {
      id: 'activity-view',
      label: 'Activity view',
      detail: 'Sidebar',
      icon: PulseIcon,
      keywords: 'sidebar',
      shortcut: 'activity-view',
      run: sidebar.showActivity
    },
    {
      id: 'shortcuts',
      label: 'Keyboard shortcuts',
      icon: QuestionMarkCircleIcon,
      keywords: 'keys help bindings',
      shortcut: 'show-shortcuts',
      suggested: true,
      movesFocus: true,
      run: actions.showShortcuts
    }
  ]
  return list.filter((command) => !!command)
}
