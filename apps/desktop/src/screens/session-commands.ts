import type { SessionController } from '@/app/session-controller'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { orderedProjects, orderedSessions } from './session-list-mapping'

/** Selects the Session `step` rows away from the selected one, in the sidebar's list order. */
function changeSelection(controller: SessionController, selected: string | undefined, step: number) {
  const { sessions, projects } = controller.sidebar.read()
  const allSessions = orderedSessions(sessions)
  const allProjects = orderedProjects(projects)
  const listOrder = [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
    ...allSessions.filter((row) => !row.pinned && !row.projectId)
  ]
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
      'next-session': () => changeSelection(controller, selected, 1)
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
