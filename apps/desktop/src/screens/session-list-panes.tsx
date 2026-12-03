import { useCallback, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SessionsColumn } from '@/components/app-shell/sidebar-list-column'
import {
  RailSearchButton,
  RailSettingsButton,
  RailStatus,
  RailViewSwitch,
  SidebarRail
} from '@/components/app-shell/sidebar-rail'
import { WindowTitle } from '@/components/app-shell/window-title'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import type { useSessionTabs } from '@/components/session-tabs/use-session-tabs'
import { ArchivedSessionList } from '@/components/session-list/archived-session-list'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { archivedSessionsView } from './session-archive-mapping'
import { SessionList, SessionSidebar } from './session-sidebar'
import { subscribeToNothing } from './session-background-tasks'
import { sessionTabs } from './session-list-mapping'
import { chooseSidebar, useSidebarPreferences } from './sidebar-preferences'
import { useSessionCheckouts } from './session-checkouts'

type SidebarPaneProps = {
  controller: SessionController
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Parameters<SessionController['openDraft']>[0]) => void
  onAddProject: () => void
  sessionActions: (row: SessionSummary) => SessionMenuActions
}

/** The sidebar's Session list; it renders when the listed Sessions or projects change. */
export function SidebarPane({ controller, ...props }: SidebarPaneProps) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const preferences = useSidebarPreferences(controller)
  const checkouts = useSessionCheckouts(controller, preferences?.view === 'activity')
  return (
    <SessionSidebar
      view={preferences?.view}
      activityOrder={preferences?.activityOrder}
      onViewChange={preferences ? (view) => chooseSidebar(controller, { view }) : undefined}
      onActivityOrderChange={
        preferences ? (activityOrder) => chooseSidebar(controller, { view: 'activity', activityOrder }) : undefined
      }
      checkouts={checkouts}
      backgroundTaskSessions={backgroundTaskSessions}
      projects={projects}
      sessions={sessions}
      selected={props.selected}
      renaming={props.renaming}
      onRenameDone={props.onRenameDone}
      onSelect={props.onSelect}
      onNew={props.onNew}
      onAddProject={props.onAddProject}
      sessionActions={props.sessionActions}
      onCommand={controller.action}
      commandId={controller.commandId}
    />
  )
}

/**
 * The floating sidebar's list column: what the view lists, New session and search over the
 * Session list. It renders when the listed Sessions or projects change.
 */
export function SidebarListPane({ controller, ...props }: SidebarPaneProps) {
  const { sessions, projects } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const preferences = useSidebarPreferences(controller)
  const view = preferences?.view ?? 'projects'
  const checkouts = useSessionCheckouts(controller, view === 'activity')
  const archive = controller.source.sessionArchive
  const archivedCount = useSyncExternalStore(archive?.subscribeArchived ?? subscribeToNothing, () =>
    archive?.readArchivedCount()
  )
  const archivedList = useSyncExternalStore(archive?.subscribeArchived ?? subscribeToNothing, () =>
    archive?.readArchived()
  )
  // The sidebar holds the archived list while it shows, as Settings does.
  const holdArchived = useCallback(() => {
    archive?.openArchived()
    return () => archive?.closeArchived()
  }, [archive])
  return (
    <SessionsColumn
      view={view}
      count={sessions.length}
      newSessionCurrent={!props.selected}
      onNewSession={() => props.onNew()}
      archived={
        archive && archivedList
          ? {
              count: archivedCount,
              watchCount: archive.watchArchivedCount,
              list: (
                <ArchivedSessionList
                  view={archivedSessionsView(archivedList, Date.now())}
                  watch={holdArchived}
                  onOpen={(id) => void controller.openArchived(id)}
                  onRestore={(id) => void archive.restore(id)}
                  onRetry={archive.retryArchived}
                  onShowMore={archive.loadMoreArchived}
                />
              )
            }
          : undefined
      }
    >
      <SessionList
        view={view}
        activityOrder={preferences?.activityOrder}
        checkouts={checkouts}
        backgroundTaskSessions={backgroundTaskSessions}
        projects={projects}
        sessions={sessions}
        selected={props.selected}
        renaming={props.renaming}
        onRenameDone={props.onRenameDone}
        onSelect={props.onSelect}
        onNew={props.onNew}
        onAddProject={props.onAddProject}
        sessionActions={props.sessionActions}
        onCommand={controller.action}
        commandId={controller.commandId}
      />
    </SessionsColumn>
  )
}

/**
 * The floating sidebar's rail: the views and search under the app's mark, the status readouts and
 * Settings at its foot.
 */
export function SidebarRailPane({
  controller,
  status,
  onOpenSettings
}: {
  controller: SessionController
  /** The readouts the classic frame's status bar holds: provider updates and usage. */
  status: ReactNode
  /** Absent while the source has no settings. */
  onOpenSettings?: () => void
}) {
  const preferences = useSidebarPreferences(controller)
  return (
    <SidebarRail
      foot={
        <>
          <RailStatus>{status}</RailStatus>
          {onOpenSettings ? <RailSettingsButton onOpen={onOpenSettings} /> : null}
        </>
      }
    >
      <RailViewSwitch
        view={preferences?.view ?? 'projects'}
        activityOrder={preferences?.activityOrder}
        onViewChange={preferences ? (view) => chooseSidebar(controller, { view }) : undefined}
        onActivityOrderChange={
          preferences ? (activityOrder) => chooseSidebar(controller, { view: 'activity', activityOrder }) : undefined
        }
      />
      <RailSearchButton />
    </SidebarRail>
  )
}

/** With one tab open, the window bar names it: its Session's mark and title, or New session. */
export function WindowTitlePane({
  controller,
  tabs
}: {
  controller: SessionController
  tabs: ReturnType<typeof useSessionTabs>
}) {
  const current = useTabViews(controller, tabs).tabs.find((tab) => tab.id === tabs.current)
  return current ? <WindowTitle title={current.title} provider={current.provider} /> : null
}

/** The open tabs' titles and marks, from the listed Sessions and the archived one being read. */
function useTabViews(controller: SessionController, tabs: ReturnType<typeof useSessionTabs>) {
  const sessions = useSyncExternalStore(controller.sidebar.subscribe, () => controller.sidebar.read().sessions)
  const archived = useSyncExternalStore(controller.selectedSession.subscribe, () => {
    const summary = controller.selectedSession.read().control?.summary
    return summary?.archive ? summary : undefined
  })
  return sessionTabs(tabs.ids, sessions, archived)
}

/** The window bar's tabs; titles and menus follow the listed Sessions. */
export function TabsPane({
  controller,
  tabs,
  sessionActions,
  crowd
}: {
  controller: SessionController
  tabs: ReturnType<typeof useSessionTabs>
  sessionActions: (row: SessionSummary) => SessionMenuActions
  /** What gives when the tabs outgrow the bar (`SessionTabStrip`). */
  crowd?: 'scroll' | 'shrink'
}) {
  const { tabs: views, rows } = useTabViews(controller, tabs)
  return (
    <SessionTabStrip
      tabs={views}
      currentId={tabs.current}
      onSelect={tabs.select}
      onClose={tabs.close}
      onNewTab={tabs.openDraftTab}
      crowd={crowd}
      menu={(sessionId) => {
        const row = rows.get(sessionId)
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: sessionActions(row) } : undefined
      }}
    />
  )
}
