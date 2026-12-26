import type { SessionController } from '@/app/session-controller'
import { appCommands, type AppCommandActions } from '@/components/session-search/app-commands'
import type { PaletteCommand } from '@/components/session-search/palette-commands'
import type { SettingsPageId } from '@/components/settings/settings-view'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { nextWaitingSession } from './session-commands'
import { orderedProjects } from './session-list-mapping'
import { settingsPages } from './settings-pages'
import { chooseSidebar } from './sidebar-preferences'

/** The actions whose state the window's frame owns. */
export type FrameActions = {
  sessionActions: (row: SessionSummary) => SessionMenuActions
  onOpenSession?: () => void
  openSettings?: (page?: SettingsPageId) => void
  toggleSidebar: () => void
  showShortcuts: () => void
  find?: () => void
  toggleChanges?: () => void
  showFiles?: () => void
}

/** What the ⌘K palette offers for the window as it is now. */
export function windowCommands(
  controller: SessionController,
  frame: FrameActions,
  sidebar = controller.sidebar.read(),
  selection = controller.selectedSession.read()
): PaletteCommand[] {
  const { source } = controller
  const { selected, control } = selection
  const { sessions, projects } = sidebar
  const row = sessions.find((session) => session.id === selected)
  const waiting = nextWaitingSession(controller, selected)
  const working = control?.sessionId === selected && control?.latestTurn?.status === 'working'
  const canOperate = source.canOperate?.() ?? true
  const start = (project?: (typeof projects)[number]) => {
    frame.onOpenSession?.()
    void controller.openDraft(project)
  }
  const actions: AppCommandActions = {
    dashboard: source.dashboard ? controller.openDashboard : undefined,
    newSession: canOperate ? () => start() : undefined,
    projects: !canOperate
      ? []
      : orderedProjects(projects).map((project) => ({
          id: project.id,
          name: project.name,
          newSession: () => start(project)
        })),
    addProject: source.draftScope === undefined ? () => void controller.addProject() : undefined,
    waiting: waiting && {
      title: waiting.title,
      open: () => {
        frame.onOpenSession?.()
        void controller.select(waiting.id)
      }
    },
    session: row && {
      title: row.title,
      // A delegated child has no row of its own, so it has no row menu either (D-77).
      menu: row.delegatedBy
        ? undefined
        : { view: { pinned: row.pinned, unread: row.unread }, actions: frame.sessionActions(row) },
      stop: working && canOperate ? () => void controller.stop() : undefined,
      find: frame.find,
      toggleChanges: frame.toggleChanges,
      showFiles: frame.showFiles
    },
    settings: frame.openSettings && { pages: settingsPages(controller), open: frame.openSettings },
    theme: source.appearance && {
      current: source.appearance.read().draft.mode,
      choose: (mode) => source.appearance!.update({ mode })
    },
    sidebar: {
      toggle: frame.toggleSidebar,
      showProjects: source.sidebarPreferences && (() => chooseSidebar(controller, { view: 'projects' })),
      showActivity: source.sidebarPreferences && (() => chooseSidebar(controller, { view: 'activity' }))
    },
    showShortcuts: frame.showShortcuts
  }
  return appCommands(actions)
}
