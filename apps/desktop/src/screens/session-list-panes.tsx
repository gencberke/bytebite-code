import { useCallback, useMemo, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import { SessionTabStrip } from '@/components/session-tabs/session-tab-strip'
import { settingsTabTitle } from '@/components/session-tabs/session-tab-wording'
import { settingsTab } from '@/components/session-tabs/session-tabs'
import type { SessionWorkspace } from './session-workspace'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { ArchiveTray } from '@/components/session-list/archive-tray'
import { useArchivedSessions } from './use-archived-sessions'
import type { SessionArchiveSource } from '@/app-source/session-archive-source'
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
      readPreview={readPreview}
      dashboard={props.dashboard}
      extensions={props.extensions}
      onExtensions={props.onExtensions}
      onDashboard={controller.source.dashboard ? controller.openDashboard : undefined}
      archive={
        controller.source.sessionArchive && (
          <SidebarArchive
            controller={controller}
            source={controller.source.sessionArchive}
            selected={props.selected}
            onOpen={controller.openArchived}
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
      onNew={props.onNew}
      onSearch={props.onSearch}
      onAddProject={props.onAddProject}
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
  source: SessionArchiveSource
  selected?: string
  onOpen: (id: string) => void
}) {
  const { view, watch } = useArchivedSessions(source)
  const justArchived = useSyncExternalStore(controller.archiveUndo.subscribe, controller.archiveUndo.read)
  return (
    <ArchiveTray
      idActions={(row) => sessionIdActions(controller, row.id, row.threadId)}
      watch={watch}
      view={view}
      selected={selected}
      justArchived={justArchived?.title}
      onUndo={() => void controller.undoArchive()}
      onOpen={onOpen}
      onRestore={(id) => void source.restore(id)}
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
  settings,
  sessionActions
}: {
  controller: SessionController
  tabs: ReturnType<SessionWorkspace['tabs']>
  settings?: SettingsTab
  sessionActions: (row: SessionSummary) => SessionMenuActions
}) {
  const { sessions, readAtMs } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const archived = useSyncExternalStore(controller.selectedSession.subscribe, () => {
    const summary = controller.selectedSession.read().control?.summary
    return summary?.archive ? summary : undefined
  })
  const { tabs: views, rows } = sessionTabs(tabs.ids, sessions, archived, { backgroundTaskSessions, readAtMs })
  return (
    <SessionTabStrip
      tabs={settings ? [...views, { id: settingsTab, title: settingsTabTitle, settings: true }] : views}
      currentId={settings?.current ? settingsTab : tabs.current}
      onSelect={(id) => (id === settingsTab ? settings?.onSelect() : tabs.select(id))}
      onClose={(id) => (id === settingsTab ? settings?.onClose() : tabs.close(id))}
      onNewTab={tabs.openDraftTab}
      menu={(sessionId) => {
        const row = rows.get(sessionId)
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: sessionActions(row) } : undefined
      }}
    />
  )
}
