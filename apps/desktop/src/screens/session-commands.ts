import type { SessionController } from '@/app/session-controller'
import type { SessionIdActions, SessionMenuActions } from '@/components/session-list/session-menu'
import { archiveFailed, copyIdFailed } from '@/components/session-list/session-list-wording'
import { rememberMenuOpener, rememberSessionNeighbors } from '@/components/session-list/session-focus-keeper'
import type { SessionSummary } from '@/generated/contracts'
import { useShortcuts } from '@/lib/use-shortcuts'
import { activitySections, localDayStart } from './activity-sections'
import { listedSessions, orderedProjects, orderedSessions } from './session-list-mapping'
import { chooseSidebar } from './sidebar-preferences'

function backgroundOf(controller: SessionController) {
  const sessions = controller.source.backgroundTasks?.backgroundTaskSessions()
  return (session: SessionSummary) => sessions?.get(session.id)
}

/**
 * The Sessions in the order the sidebar lists them, in the view it shows: a delegated child its
 * active parent leads to is not among them (D-77, sixth outside review).
 */
function sidebarOrder(controller: SessionController, listOwner: SessionController) {
  const { sessions: all, projects, readAtMs } = controller.sidebar.read()
  const sessions = listedSessions(all)
  const preferences = listOwner.source.sidebarPreferences?.read()
  if (preferences?.view === 'activity')
    return activitySections(
      sessions,
      preferences.activityGrouping,
      backgroundOf(controller),
      localDayStart(Date.now()),
      Date.now(),
      (session) => readAtMs[session.id]
    ).flatMap((section) => section.sessions)
  const allSessions = orderedSessions(sessions)
  const allProjects = orderedProjects(projects)
  return [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) => allSessions.filter((row) => !row.pinned && row.projectId === project.id)),
    ...allSessions.filter((row) => !row.pinned && !row.projectId)
  ]
}

/** The Sessions that need the user, in Activity's order: failures, approvals, questions, then held queues. */
export function waitingSessions(controller: SessionController) {
  const sections = activitySections(
    listedSessions(controller.sidebar.read().sessions),
    { attention: true, lastActivity: false },
    backgroundOf(controller),
    localDayStart(Date.now())
  )
  return sections.find((section) => section.id === 'needs-you')?.sessions ?? []
}

/** The waiting Session after the open one. It wraps around, and is absent when no other one waits. */
export function nextWaitingSession(controller: SessionController, selected: string | undefined) {
  const waiting = waitingSessions(controller)
  const next = waiting[(waiting.findIndex((row) => row.id === selected) + 1) % waiting.length]
  return next?.id === selected ? undefined : next
}

/** Selects the Session `step` rows away from the selected one, in the sidebar's list order. */
function changeSelection(
  controller: SessionController,
  selected: string | undefined,
  step: number,
  listOwner: SessionController,
  onOpenSession?: () => void
) {
  const listOrder = sidebarOrder(controller, listOwner)
  if (!listOrder.length) return
  const current = listOrder.findIndex((row) => row.id === selected)
  const next =
    current < 0 ? (step > 0 ? 0 : listOrder.length - 1) : Math.max(0, Math.min(listOrder.length - 1, current + step))
  onOpenSession?.()
  void controller.select(listOrder[next]!.id)
}

/** The Session screen's keyboard shortcuts; the frame supplies the ones that change its own state. */
export function useSessionShortcuts(
  controller: SessionController,
  {
    listOwner = controller,
    selected,
    enabled,
    onOpenSettings,
    onToggleSidebar,
    onToggleChanges,
    onOpenSession,
    onNewTab,
    onCloseTab,
    onShowShortcuts
  }: {
    /** Holds the list's view when it shows several computers. */
    listOwner?: SessionController
    selected: string | undefined
    enabled: boolean
    onOpenSettings?: () => void
    onToggleSidebar: () => void
    onToggleChanges?: () => void
    onOpenSession?: () => void
    onNewTab?: () => void
    /** Absent with one tab open: the key then closes the window, as the system does. */
    onCloseTab?: () => void
    onShowShortcuts?: () => void
  }
) {
  const canOperate = controller.source.canOperate?.() ?? true
  const requestClose = controller.platform.requestWindowClose
  const closeWindow = requestClose
    ? () => void requestClose().catch(() => controller.setError('Could not close the window.'))
    : undefined
  useShortcuts(
    {
      'open-settings': onOpenSettings,
      'toggle-sidebar': onToggleSidebar,
      'toggle-changes': onToggleChanges,
      dashboard: controller.source.dashboard ? controller.openDashboard : undefined,
      'new-session': canOperate
        ? () => {
            onOpenSession?.()
            void controller.openDraft()
          }
        : undefined,
      'new-tab':
        canOperate && onNewTab
          ? () => {
              onOpenSession?.()
              onNewTab()
            }
          : undefined,
      'close-tab': onCloseTab ?? closeWindow,
      'show-shortcuts': onShowShortcuts,
      'next-waiting': () => {
        const next = nextWaitingSession(controller, selected)
        if (next) {
          onOpenSession?.()
          void controller.select(next.id)
        }
      },
      'previous-session': () => changeSelection(controller, selected, -1, listOwner, onOpenSession),
      'next-session': () => changeSelection(controller, selected, 1, listOwner, onOpenSession),
      'projects-view': listOwner.source.sidebarPreferences
        ? () => chooseSidebar(listOwner, { view: 'projects' })
        : undefined,
      'activity-view': listOwner.source.sidebarPreferences
        ? () => chooseSidebar(listOwner, { view: 'activity' })
        : undefined
    },
    enabled
  )
}

export function sessionIdActions(
  controller: SessionController,
  writeText: (text: string) => Promise<void>,
  id: string,
  threadId?: string | null
): SessionIdActions {
  const copy = async (value: string) => {
    try {
      await writeText(value)
    } catch {
      controller.setError(copyIdFailed(value))
    }
  }
  return {
    onCopySessionId: () => void copy(id),
    onCopyThreadId: threadId ? () => void copy(threadId) : undefined
  }
}

/**
 * A Session row's menu commands; renaming and deleting go through the frame, which owns their state.
 * Archive is offered where the source can archive (GEN-45). A refusal, such as a working Turn, shows
 * where the user is, as the other sidebar actions' failures do; nothing is interrupted. A refusal
 * for running delegated tasks opens the choice instead, which answers it (GEN-69).
 */
export function sessionMenuActions(
  controller: SessionController,
  frame: {
    writeText: (text: string) => Promise<void>
    onRename: (row: SessionSummary) => void
    onDelete: (row: SessionSummary) => void
  }
) {
  const ids = (row: SessionSummary) =>
    sessionIdActions(controller, frame.writeText, row.id, row.providerConversationReference)
  if (controller.source.draftScope !== undefined)
    return (row: SessionSummary): SessionMenuActions => ({ ids: ids(row) })
  return (row: SessionSummary): SessionMenuActions => ({
    ids: ids(row),
    onFork: controller.canFork(row) ? () => void controller.createFork(row.id) : undefined,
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
    onArchive: controller.source.sessionArchive
      ? () => {
          const archive = controller.source.sessionArchive!
          const offerUndo = controller.prepareArchiveUndo(row.id, row.title)
          const restoreFocus = rememberSessionNeighbors(row.id)
          const returnFocus = rememberMenuOpener(row.id)
          void controller.workAction(async () => {
            const receipt = await archive.archive(row.id)
            if (receipt.accepted) {
              offerUndo()
              restoreFocus()
              return receipt
            }
            const blocker = receipt.archiveBlocker
            if (blocker?.kind !== 'delegatedTasks')
              return { ...receipt, error: archiveFailed(row.title, receipt.error) }
            controller.archiveChoice.open(row.id, blocker.tasks, { opener: returnFocus, neighbors: restoreFocus })
            // The choice answers this refusal, so it is not shown as an error.
            return { ...receipt, accepted: true, error: null }
          })
        }
      : undefined,
    onDelete: () => frame.onDelete(row)
  })
}
