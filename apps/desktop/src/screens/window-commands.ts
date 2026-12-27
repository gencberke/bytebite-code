import type { EnvironmentList } from '@/app/environment-lists'
import type { SessionController } from '@/app/session-controller'
import { appCommands, type AppCommandActions } from '@/components/session-search/app-commands'
import type { PaletteCommand } from '@/components/session-search/palette-commands'
import type { SettingsPageId } from '@/components/settings/settings-view'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { sessionNavigation, type SessionNavigation } from './session-commands'
import { orderedProjects } from './session-list-mapping'
import { settingsPages } from './settings-pages'
import { chooseSidebar } from './sidebar-preferences'

/** The actions whose state the window's frame owns. */
export type FrameActions = {
  windowController?: SessionController
  onDashboard?: () => void
  listOwner?: SessionController
  navigate?: SessionNavigation
  filteredDraft?: EnvironmentList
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
  const windowController = frame.windowController ?? controller
  const listOwner = frame.listOwner ?? windowController
  const { appearance, dashboard } = windowController.source
  const { selected, control } = selection
  const { sessions } = sidebar
  const { filteredDraft } = frame
  const projects = (filteredDraft?.controller.sidebar.read() ?? sidebar).projects
  const row = sessions.find((session) => session.id === selected)
  const waiting = (
    frame.navigate ?? sessionNavigation(controller, selected, listOwner, undefined, undefined, frame.onOpenSession)
  )('waiting')
  const working = control?.sessionId === selected && control?.latestTurn?.status === 'working'
  const canOperate = source.canOperate?.() ?? true
  const canStart = filteredDraft ? filteredDraft.controller.source.canOperate?.() !== false : canOperate
  const start = (project?: (typeof projects)[number]) => {
    if (filteredDraft) return filteredDraft.draft(project)
    frame.onOpenSession?.()
    void controller.openDraft(project)
  }
  const actions: AppCommandActions = {
    dashboard: frame.onDashboard ?? (dashboard ? controller.openDashboard : undefined),
    newSession: canStart ? () => start() : undefined,
    projects: !canStart
      ? []
      : orderedProjects(projects).map((project) => ({
          id: project.id,
          name: project.name,
          newSession: () => start(project)
        })),
    addProject: source.draftScope === undefined ? () => void controller.addProject() : undefined,
    waiting,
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
    settings: frame.openSettings && { pages: settingsPages(windowController), open: frame.openSettings },
    theme: appearance && {
      current: appearance.read().draft.mode,
      choose: (mode) => appearance.update({ mode })
    },
    sidebar: {
      toggle: frame.toggleSidebar,
      showProjects: listOwner.source.sidebarPreferences && (() => chooseSidebar(listOwner, { view: 'projects' })),
      showActivity: listOwner.source.sidebarPreferences && (() => chooseSidebar(listOwner, { view: 'activity' }))
    },
    showShortcuts: frame.showShortcuts
  }
  return appCommands(actions)
}
