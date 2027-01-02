import { useSyncExternalStore } from 'react'
import { activityKey, activityPreferences, keepOpened, keptSession } from '@/app/activity-preferences'
import { defaultActivityGrouping } from '@/lib/activity-grouping'
import { activityList } from './activity-list'
import type { EnvironmentList, EnvironmentLists } from '@/app/environment-lists'
import type { EnvironmentMenu } from '@/components/remote/environment'
import type { SessionController } from '@/app/session-controller'
import type { SessionIdActions, SessionMenuActions } from '@/components/session-list/session-menu'
import { archiveFailed, copyIdFailed } from '@/components/session-list/session-list-wording'
import {
  rememberMenuOpener,
  rememberSessionNeighbors,
  sidebarRowId
} from '@/components/session-list/session-focus-keeper'
import type { SessionSummary } from '@/generated/contracts'
import { projectSortKey, type ProjectSortChoices } from '@/lib/project-sort'
import { useShortcuts } from '@/lib/use-shortcuts'
import { activitySections, localDayStart } from './activity-sections'
import { listedSessions, orderedProjects, orderedSessions, sortedProjectSessions } from './session-list-mapping'
import { subscribeToNothing } from './session-background-tasks'
import { chooseSidebar } from './sidebar-preferences'

function backgroundOf(controller: SessionController) {
  const sessions = controller.source.backgroundTasks?.backgroundTaskSessions()
  return (session: SessionSummary) => sessions?.get(session.id)
}

/**
 * The Sessions in the order the sidebar lists them, in the view it shows: a delegated child its
 * active parent leads to is not among them (D-77, sixth outside review).
 */
function projectOrder(controller: SessionController, computer?: string, sorts?: ProjectSortChoices) {
  const { sessions: all, projects } = controller.sidebar.read()
  const sessions = listedSessions(all)
  const allSessions = orderedSessions(sessions)
  const allProjects = orderedProjects(projects)
  const remote = controller.source.draftScope === undefined ? undefined : (computer ?? '')
  return [
    ...allSessions.filter((row) => row.pinned),
    ...allProjects.flatMap((project) =>
      sortedProjectSessions(
        allSessions.filter((row) => !row.pinned && row.projectId === project.id),
        sorts?.[projectSortKey(project.id, remote)]
      )
    ),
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

type SessionRoute = { title: string; open(): void }
export type SessionNavigation = (step: 1 | -1 | 'waiting') => SessionRoute | undefined

/** Read on invocation. Device cursors must not re-render the window just to
 * keep its keyboard routes current. Activity interleaves all computers. */
export function sessionNavigation(
  active: SessionController,
  selected: string | undefined,
  owner: SessionController,
  lists?: EnvironmentLists,
  menu?: EnvironmentMenu,
  openSession?: () => void,
  mobile = false
): SessionNavigation {
  return (step) => {
    const entries = lists?.read() ?? []
    const only = mobile ? lists?.view.read().only : undefined
    const limited = only && entries.some((entry) => entry.id === only) ? only : undefined
    const sources =
      entries.length && menu
        ? menu.computers.flatMap(({ id }) => {
            if (limited && id !== limited) return []
            const entry = entries.find((item) => item.id === id)
            if (!entry) return []
            return [{ id, controller: id === menu.id ? active : entry.controller }]
          })
        : [{ id: menu?.id, controller: active }]
    const preferences = owner.source.sidebarPreferences?.read()
    const activity = preferences?.view === 'activity'
    const bySession = new Map<SessionSummary, (typeof sources)[number]>()
    const parts = sources.map((source) => {
      const { controller } = source
      const sidebar = controller.sidebar.read()
      const sessions =
        activity || step === 'waiting'
          ? listedSessions(sidebar.sessions)
          : projectOrder(controller, source.id, preferences?.projectSort)
      for (const row of sessions) bySession.set(row, source)
      return {
        ...source,
        sessions,
        readAtMs: sidebar.readAtMs,
        backgroundTaskSessions: controller.source.backgroundTasks?.backgroundTaskSessions(),
        checkouts: controller.source.sessionCheckouts?.read()
      }
    })
    const part = parts.find((entry) => entry.controller === active) ?? parts[0]
    if (!part) return
    let rows: SessionSummary[]
    if (activity || step === 'waiting') {
      const now = Date.now()
      const view = activity ? activityPreferences().read() : undefined
      const { sections } = activityList(
        part,
        parts.filter((entry) => entry !== part),
        step === 'waiting'
          ? { attention: true, lastActivity: false }
          : mobile
            ? defaultActivityGrouping
            : (preferences?.activityGrouping ?? defaultActivityGrouping),
        mobile ? {} : (view?.filters ?? {}),
        localDayStart(now),
        now,
        view && keptSession(view, menu?.id, selected)
      )
      rows = sections
        .filter((section) => (step === 'waiting' ? section.id === 'needs-you' : !view?.folded.includes(section.id)))
        .flatMap((section) => section.sessions)
    } else {
      rows = parts.flatMap((entry) => entry.sessions)
    }
    if (!rows.length) return
    const current = rows.findIndex((row) => row.id === selected && bySession.get(row)?.controller === active)
    const index =
      step === 'waiting'
        ? (current + 1) % rows.length
        : current < 0
          ? step > 0
            ? 0
            : rows.length - 1
          : Math.min(rows.length - 1, Math.max(0, current + step))
    if (index === current) return
    const row = rows[index]!
    const { controller, id } = bySession.get(row)!
    const other = entries.find((entry) => entry.controller === controller)
    return {
      title: row.title,
      open() {
        if (activity) keepOpened(activityKey(id, row.id))
        if (controller === active) {
          openSession?.()
          void active.select(row.id)
        } else if (other && lists?.read().includes(other)) {
          other.open(row.id)
          if (!other.sharedWindow && menu) {
            lists.arriving = true
            menu.onSelect(other.id)
          }
        }
      }
    }
  }
}

/** On a phone the visible list can belong to a different computer from
 * the conversation underneath. The same target owns its grant and projects. */
export function useFilteredDraft(
  mobile: boolean,
  lists?: EnvironmentLists,
  menu?: EnvironmentMenu
): EnvironmentList | undefined {
  const only = useSyncExternalStore(lists?.view.subscribe ?? subscribeToNothing, () =>
    mobile ? lists?.view.read().only : undefined
  )
  const target = useSyncExternalStore(lists?.subscribe ?? subscribeToNothing, () =>
    only && only !== menu?.id ? lists?.read().find((list) => list.id === only) : undefined
  )
  if (!target || !lists || !menu) return
  return {
    ...target,
    draft(project) {
      if (
        !lists.read().includes(target) ||
        lists.view.read().only !== target.id ||
        target.controller.source.canOperate?.() === false
      )
        return
      target.draft(project)
      if (!target.sharedWindow) {
        lists.arriving = true
        menu.onSelect(target.id)
      }
    }
  }
}

/** The Session screen's keyboard shortcuts; the frame supplies the ones that change its own state. */
export function useSessionShortcuts(
  controller: SessionController,
  {
    listOwner = controller,
    windowController = controller,
    selected,
    navigate,
    filteredDraft,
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
    windowController?: SessionController
    selected?: string
    navigate?: SessionNavigation
    filteredDraft?: EnvironmentList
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
  const route = navigate ?? sessionNavigation(controller, selected, listOwner, undefined, undefined, onOpenSession)
  const canOperate = (filteredDraft?.controller ?? controller).source.canOperate?.() ?? true
  const requestClose = windowController.platform.requestWindowClose
  const closeWindow = requestClose
    ? () => void requestClose().catch(() => controller.setError('Could not close the window.'))
    : undefined
  useShortcuts(
    {
      'open-settings': onOpenSettings,
      'toggle-sidebar': onToggleSidebar,
      'toggle-changes': onToggleChanges,
      'new-session': canOperate
        ? () => {
            if (filteredDraft) return filteredDraft.draft()
            onOpenSession?.()
            void controller.openDraft()
          }
        : undefined,
      'new-tab':
        canOperate && onNewTab
          ? () => {
              if (filteredDraft) return filteredDraft.draft()
              onOpenSession?.()
              onNewTab()
            }
          : undefined,
      'close-tab': onCloseTab ?? closeWindow,
      'show-shortcuts': onShowShortcuts,
      'next-waiting': () => route('waiting')?.open(),
      'previous-session': () => route(-1)?.open(),
      'next-session': () => route(1)?.open(),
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
  threadId?: string | null,
  report?: (message?: string) => void
): SessionIdActions {
  const copy = async (value: string) => {
    try {
      await writeText(value)
    } catch {
      if (report) report(copyIdFailed(value))
      else controller.setError(copyIdFailed(value))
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
    otherComputer?: string
    openFork?: (id: string) => void
    report?: (message?: string) => void
    onRename: (row: SessionSummary) => void
    onDelete: (row: SessionSummary) => void
  }
) {
  const ids = (row: SessionSummary) =>
    sessionIdActions(controller, frame.writeText, row.id, row.providerConversationReference, frame.report)
  const remote = controller.source.draftScope !== undefined
  if (remote && !controller.source.sessionArchive)
    return (row: SessionSummary): SessionMenuActions => ({ ids: ids(row) })
  return (row: SessionSummary): SessionMenuActions => ({
    ids: ids(row),
    onFork: controller.canFork(row)
      ? () => void controller.createFork(row.id, null, { open: frame.openFork, report: frame.report })
      : undefined,
    onRename: () => frame.onRename(row),
    onTogglePin: () => {
      void controller.action(
        {
          kind: 'pinSession',
          commandId: controller.commandId(),
          sessionId: row.id,
          pinned: !row.pinned
        },
        frame.report
      )
    },
    onToggleUnread: () => {
      void controller.action(
        {
          kind: 'markSession',
          commandId: controller.commandId(),
          sessionId: row.id,
          unread: !row.unread
        },
        frame.report
      )
    },
    onPromote:
      remote || row.projectId
        ? undefined
        : () => {
            void controller.action({ kind: 'promoteFolder', commandId: controller.commandId(), folder: row.workspace })
          },
    onArchive: controller.source.sessionArchive
      ? () => {
          const archive = controller.source.sessionArchive
          if (!archive) return
          const offerUndo = controller.prepareArchiveUndo(row.id, row.title)
          const rowId = sidebarRowId(row.id, frame.otherComputer)
          const restoreFocus = rememberSessionNeighbors(rowId)
          const returnFocus = rememberMenuOpener(rowId)
          void controller.workAction(
            async () => {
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
            },
            undefined,
            frame.report
          )
        }
      : undefined,
    onDelete: remote ? undefined : () => frame.onDelete(row)
  })
}
