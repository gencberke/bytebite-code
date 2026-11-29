import type { SessionController } from '@/app/session-controller'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { activitySections, localDayStart } from './activity-sections'
import { orderedProjects, orderedSessions } from './session-list-mapping'
import { chooseSidebar } from './sidebar-preferences'

/** The Sessions in the order the sidebar lists them, in the view it shows. */
function sidebarOrder(controller: SessionController) {
  const { sessions, projects } = controller.sidebar.read()
  const preferences = controller.source.sidebarPreferences?.read()
  if (preferences?.view === 'activity')
    return activitySections(
      sessions,
      preferences.activityOrder,
      controller.source.backgroundTasks?.backgroundTaskSessions(),
      localDayStart(Date.now())
    ).flatMap((section) => section.sessions)
  const allSessions = orderedSessions(sessions)
  const allProjects = orderedProjects(projects)
  return [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
    ...allSessions.filter((row) => !row.pinned && !row.projectId)
  ]
}

/** Selects the Session `step` rows away from the selected one, in the sidebar's list order. */
function changeSelection(controller: SessionController, selected: string | undefined, step: number) {
  const listOrder = sidebarOrder(controller)
  if (!listOrder.length) return
  const current = listOrder.findIndex((row) => row.id === selected)
  const next =
    current < 0 ? (step > 0 ? 0 : listOrder.length - 1) : Math.max(0, Math.min(listOrder.length - 1, current + step))
  void controller.select(listOrder[next]!.id)
}

/** The Session screen's keyboard shortcuts; the frame supplies the ones that change its own state. */
export function useSessionShortcuts(
  controller: SessionController,
  {
    selected,
    enabled,
    onOpenSettings,
    onToggleSidebar,
    onToggleChanges
  }: {
    selected: string | undefined
    enabled: boolean
    onOpenSettings?: () => void
    onToggleSidebar: () => void
    onToggleChanges?: () => void
  }
) {
  useShortcuts(
    {
      'open-settings': onOpenSettings,
      'toggle-sidebar': onToggleSidebar,
      'toggle-changes': onToggleChanges,
      'new-session': () => {
        void controller.openDraft()
      },
      'previous-session': () => changeSelection(controller, selected, -1),
      'next-session': () => changeSelection(controller, selected, 1),
      'projects-view': controller.source.sidebarPreferences
        ? () => chooseSidebar(controller, { view: 'projects' })
        : undefined,
      'activity-view': controller.source.sidebarPreferences
        ? () => chooseSidebar(controller, { view: 'activity' })
        : undefined
    },
    enabled
  )
}

/** A Session row's menu commands; renaming and deleting go through the frame, which owns their state. */
export function sessionMenuActions(
  controller: SessionController,
  frame: { onRename: (row: SessionSummary) => void; onDelete: (row: SessionSummary) => void }
) {
  return (row: SessionSummary): SessionMenuActions => ({
    onRename: () => frame.onRename(row),
    onTogglePin: () => {
      void controller.action({
        kind: 'pinSession',
        commandId: controller.commandId(),
        sessionId: row.id,
        pinned: !row.pinned
      })
    },
    onToggleUnread: () => {
      void controller.action({
        kind: 'markSession',
        commandId: controller.commandId(),
        sessionId: row.id,
        unread: !row.unread
      })
    },
    onPromote: row.projectId
      ? undefined
      : () => {
          void controller.action({ kind: 'promoteFolder', commandId: controller.commandId(), folder: row.workspace })
        },
    onDelete: () => frame.onDelete(row)
  })
}
