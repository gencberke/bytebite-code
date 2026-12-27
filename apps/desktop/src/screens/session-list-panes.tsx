import { ClipboardWriter } from '@/components/session-timeline/copy-button'
import { useContext, useSyncExternalStore } from 'react'
import { EnvironmentListsContext, type EnvironmentLists } from '@/app/environment-lists'
import { DeviceFilter } from '@/components/remote/device-filter'
import { EnvironmentContext } from '@/components/remote/environment'
import { useSessionComputer } from '@/components/remote/session-computer'
import { listOwner, useMergedLists, type ListedEnvironment } from './merged-lists'
import { SessionArchiveChoice } from './session-archive-choice'
import { SessionDeletion } from './session-deletion'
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
import { sessionIdActions, sessionMenuActions } from './session-commands'
import { SessionSidebar, type SidebarPart } from './session-sidebar'
import { subscribeToNothing } from './session-background-tasks'
import { sessionTabs } from './session-list-mapping'
import { chooseSidebar, useSidebarPreferences } from './sidebar-preferences'

/** Reads what a row's hover card shows of a Session. */
function previewReader(controller: SessionController) {
  return async (id: string, signal: AbortSignal) => {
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
  }
}

const noView = {}

/** The sidebar's Session list; it renders when the listed Sessions or projects of a computer change. */
export function SidebarPane({
  controller,
  ...props
}: {
  controller: SessionController
  mobile?: boolean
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
  const menu = useContext(EnvironmentContext)
  const environments = useContext(EnvironmentListsContext)
  const writeText = useContext(ClipboardWriter)
  const archive = controller.source.sessionArchive ?? controller.source.archivedSessions
  const owner = listOwner(environments, menu, controller)
  const preferences = useSidebarPreferences(owner)
  const lists = useMergedLists(controller, preferences?.view === 'activity')
  // A row's menu acts on its own computer, so its editor and dialogs do too.
  const { only, change }: ReturnType<EnvironmentLists['view']['read']> = useSyncExternalStore(
    environments?.view.subscribe ?? subscribeToNothing,
    () => environments?.view.read() ?? noView
  )
  const narrow = props.mobile && preferences?.view !== 'activity' && lists.length > 1
  const chosen = narrow && lists.some((list) => list.id === only) ? only : undefined
  const arrive = (id: string, act: () => void) => {
    if (!menu || !environments) return
    act()
    environments.arriving = true
    menu.onSelect(id)
  }
  const part = ({ id, controller: from, device, other, ...list }: ListedEnvironment): SidebarPart => ({
    id,
    device,
    remote: from.source.draftScope !== undefined,
    canOperate: from.source.canOperate?.(),
    readPreview: props.mobile ? undefined : previewReaderOf(from),
    projects: list.projects,
    sessions: list.sessions,
    readAtMs: list.readAtMs,
    backgroundTaskSessions: list.background,
    checkouts: list.checkouts,
    onCommand: from.action,
    commandId: from.commandId,
    ...(other
      ? {
          renaming: change?.kind === 'rename' && change.list === other ? change.session.id : undefined,
          onRenameDone: () => environments?.edit(),
          onSelect: (session) => arrive(id, () => other.open(session)),
          onNew: (project) => arrive(id, () => other.draft(project)),
          sessionActions: sessionMenuActions(from, {
            writeText,
            onRename: (session) => environments?.edit({ list: other, session, kind: 'rename' }),
            onDelete: (session) => {
              if (session.worktree) from.worktrees.previewDeletion(session.id)
              environments?.edit({ list: other, session, kind: 'delete' })
            }
          })
        }
      : {
          selected: props.selected,
          renaming: props.renaming,
          onRenameDone: props.onRenameDone,
          onSelect: props.onSelect,
          onNew: props.onNew,
          onAddProject: from.source.draftScope === undefined ? props.onAddProject : undefined,
          sessionActions: props.sessionActions
        })
  })
  const shown = lists.filter((list) => !chosen || list.id === chosen)
  const own = lists.find((list) => !list.other)!
  const others = shown.filter((list) => list.other)
  // Narrowed to another computer, the one on screen lists nothing and New session starts there.
  const ownPart = shown.includes(own)
    ? part(own)
    : { ...part({ ...own, sessions: [], projects: [] }), onNew: part(shown[0]!).onNew }
  return (
    <>
      <SessionSidebar
        {...ownPart}
        others={others.length ? others.map(part) : undefined}
        before={shown.indexOf(own) < 0 ? 0 : shown.indexOf(own)}
        memory={environments?.memory}
        mobile={props.mobile}
        mobileAccount={
          narrow ? (
            <DeviceFilter
              devices={lists.flatMap(({ id, device }) => (device ? [{ id, name: device.name }] : []))}
              only={chosen}
              onChange={environments?.narrow ?? (() => {})}
            />
          ) : undefined
        }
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
        onViewChange={preferences ? (view) => chooseSidebar(owner, { view }) : undefined}
        onActivityGroupingChange={
          preferences ? (activityGrouping) => chooseSidebar(owner, { view: 'activity', activityGrouping }) : undefined
        }
        onSearch={props.onSearch}
      />
      {lists.map(({ id, other }) => other && <SessionArchiveChoice key={id} controller={other.controller} />)}
      {change && (
        <SessionDeletion
          controller={change.list.controller}
          session={change.kind === 'delete' ? change.session : undefined}
          onClose={() => environments?.edit()}
        />
      )}
    </>
  )
}

const readers = new WeakMap<SessionController, ReturnType<typeof previewReader>>()
/** One reader per computer, so a list update leaves its rows alone. */
function previewReaderOf(controller: SessionController) {
  let reader = readers.get(controller)
  if (!reader) readers.set(controller, (reader = previewReader(controller)))
  return reader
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
  const computer = useSessionComputer()
  const { sessions, projects, readAtMs } = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const source = controller.source.backgroundTasks
  const backgroundTaskSessions = useSyncExternalStore(source?.subscribe ?? subscribeToNothing, () =>
    source?.backgroundTaskSessions()
  )
  const archived = useSyncExternalStore(controller.selectedSession.subscribe, () => {
    const summary = controller.selectedSession.read().control?.summary
    return summary?.archive ? summary : undefined
  })
  const { tabs: views, rows } = sessionTabs(
    tabs.ids,
    sessions,
    archived,
    { backgroundTaskSessions, readAtMs },
    computer?.remote ? computer : undefined
  )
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
