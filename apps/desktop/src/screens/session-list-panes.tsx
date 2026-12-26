import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { type ReactNode, useCallback, useContext, useMemo, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { MobileSessionTitle } from '@/components/app-shell/mobile-session-title'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import { settingsTabTitle } from '@/components/session-tabs/session-tab-wording'
import { settingsTab } from '@/components/session-tabs/session-tabs'
import type { SessionWorkspace } from './session-workspace'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { ArchiveTray } from '@/components/session-list/archive-tray'
import { useArchivedSessions } from './use-archived-sessions'
import type { ArchivedSessionsSource } from '@/app-source/session-archive-source'
import { sessionIdActions } from './session-commands'
import { SessionSidebar } from './session-sidebar'
import { subscribeToNothing } from './session-background-tasks'
import { listedSessions, sessionTabs } from './session-list-mapping'
import { chooseSidebar, useSidebarPreferences } from './sidebar-preferences'
import { useSessionCheckouts } from './session-checkouts'

/** The sidebar's Session list; it renders when the listed Sessions or projects change. */
export function SidebarPane({
  controller,
  ...props
}: {
  controller: SessionController
  mobile?: boolean
  mobileAccount?: ReactNode
  onOpenSession?: () => void
  dashboard?: boolean
  extensions?: boolean
  onExtensions?: () => void
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Parameters<SessionController['openDraft']>[0]) => void
  onSearch?: () => void
  onAddProject: () => void
  sessionActions: (row: SessionSummary) => SessionMenuActions
}) {
  const {
    sessions: all,
    projects,
    readAtMs
  } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  // Delegated children stay in the store for selection and notifications, off the list (D-77).
  const sessions = useMemo(() => listedSessions(all), [all])
  const archive = controller.source.sessionArchive ?? controller.source.archivedSessions
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const preferences = useSidebarPreferences(controller)
  const checkouts = useSessionCheckouts(controller, preferences?.view === 'activity')
  const readPreview = useCallback(
    async (id: string, signal: AbortSignal) => {
      const release = await controller.historyReads.wait(signal)
      if (!release) return {}
      try {
        const { latestTurn } = await controller.source.historyReader.control(id)
        return {
          prompt: latestTurn?.userMessage?.text.preview.trim(),
          reply: latestTurn?.finalAssistantMessage?.text.preview.trim(),
          model: latestTurn?.resolvedModel || latestTurn?.modelId.preview
        }
      } finally {
        release()
      }
    },
    [controller]
  )
  return (
    <SessionSidebar
      remote={controller.source.draftScope !== undefined}
      mobile={props.mobile}
      mobileAccount={props.mobileAccount}
      readPreview={props.mobile ? undefined : readPreview}
      dashboard={props.dashboard}
      extensions={props.extensions}
      onExtensions={props.onExtensions}
      onDashboard={!props.mobile && controller.source.dashboard ? controller.openDashboard : undefined}
      archive={
        archive && (
          <SidebarArchive
            controller={controller}
            source={archive}
            selected={props.selected}
            onOpen={(id) => {
              props.onOpenSession?.()
              void controller.openArchived(id)
            }}
          />
        )
      }
      view={preferences?.view}
      activityGrouping={preferences?.activityGrouping}
      onViewChange={preferences ? (view) => chooseSidebar(controller, { view }) : undefined}
      onActivityGroupingChange={
        preferences
          ? (activityGrouping) => chooseSidebar(controller, { view: 'activity', activityGrouping })
          : undefined
      }
      checkouts={checkouts}
      backgroundTaskSessions={backgroundTaskSessions}
      readAtMs={readAtMs}
      projects={projects}
      sessions={sessions}
      selected={props.selected}
      renaming={props.renaming}
      onRenameDone={props.onRenameDone}
      onSelect={props.onSelect}
      canOperate={controller.source.canOperate?.()}
      onNew={props.onNew}
      onSearch={props.onSearch}
      onAddProject={controller.source.draftScope === undefined ? props.onAddProject : undefined}
      sessionActions={props.sessionActions}
      onCommand={controller.action}
      commandId={controller.commandId}
    />
  )
}

function SidebarArchive({
  controller,
  source,
  selected,
  onOpen
}: {
  controller: SessionController
  source: ArchivedSessionsSource
  selected?: string
  onOpen: (id: string) => void
}) {
  const writeText = useContext(ClipboardWriter)
  const { view, watch } = useArchivedSessions(source)
  const writable = controller.source.sessionArchive
  const justArchived = useSyncExternalStore(controller.archiveUndo.subscribe, controller.archiveUndo.read)
  return (
    <ArchiveTray
      idActions={(row) => sessionIdActions(controller, writeText, row.id, row.threadId)}
      watch={watch}
      view={view}
      selected={selected}
      justArchived={justArchived?.title}
      onUndo={writable ? () => void controller.undoArchive() : undefined}
      onOpen={onOpen}
      onRestore={writable ? (id) => void writable.restore(id) : undefined}
      onRetry={source.retryArchived}
      onShowMore={source.loadMoreArchived}
    />
  )
}

/** What the strip needs of the Settings tab it holds. */
export type SettingsTab = { current: boolean; onSelect: () => void; onClose: () => void }

/** One strip's tabs, Settings last when it holds it; titles, states and menus follow the listed Sessions. */
export function TabsPane({
  controller,
  tabs,
  mobile,
  settings,
  sessionActions
}: {
  controller: SessionController
  tabs: ReturnType<SessionWorkspace['tabs']>
  mobile?: boolean
  settings?: SettingsTab
  sessionActions: (row: SessionSummary) => SessionMenuActions
}) {
  const { sessions, projects, readAtMs } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const archived = useSyncExternalStore(controller.selectedSession.subscribe, () => {
    const summary = controller.selectedSession.read().control?.summary
    return summary?.archive ? summary : undefined
  })
  const { tabs: views, rows } = sessionTabs(tabs.ids, sessions, archived, { backgroundTaskSessions, readAtMs })
  if (mobile) {
    const projectId = rows.get(tabs.current)?.projectId
    return (
      <MobileSessionTitle
        tab={views.find((tab) => tab.id === tabs.current)}
        project={projects.find((project) => project.id === projectId)?.name}
      />
    )
  }
  return (
    <SessionTabStrip
      tabs={settings ? [...views, { id: settingsTab, title: settingsTabTitle, settings: true }] : views}
      currentId={settings?.current ? settingsTab : tabs.current}
      onSelect={(id) => (id === settingsTab ? settings?.onSelect() : tabs.select(id))}
      onClose={(id) => (id === settingsTab ? settings?.onClose() : tabs.close(id))}
      onNewTab={controller.source.canOperate?.() === false ? undefined : tabs.openDraftTab}
      menu={(sessionId) => {
        const row = rows.get(sessionId)
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: sessionActions(row) } : undefined
      }}
    />
  )
}
