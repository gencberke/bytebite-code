import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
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
import { draftTab, settingsTab } from '@/components/session-tabs/session-tabs'
import type { SessionWorkspace } from './session-workspace'
import type { SessionMenuActions } from '@/components/session-list/session-menu'
import type { SessionSummary } from '@/generated/contracts'
import { ComputerArchive } from './computer-archive'
import { sessionMenuActions } from './session-commands'
import { SessionSidebar, type SidebarPart } from './session-sidebar'
import { subscribeToNothing } from './session-background-tasks'
import { sessionTabs } from './session-list-mapping'
import { chooseProjectSort, chooseSidebar, useSidebarPreferences } from './sidebar-preferences'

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
  workspace?: SessionWorkspace
  mobile?: boolean
  onOpenSession?: () => void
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
  const owner = listOwner(environments, menu, controller)
  const preferences = useSidebarPreferences(owner)
  const lists = useMergedLists(controller, preferences?.view === 'activity')
  // A row's menu acts on its own computer, so its editor and dialogs do too.
  const { only, change, failure }: ReturnType<EnvironmentLists['view']['read']> = useSyncExternalStore(
    environments?.view.subscribe ?? subscribeToNothing,
    () => environments?.view.read() ?? noView
  )
  const narrow = props.mobile && lists.length > 1
  const chosen = narrow && lists.some((list) => list.id === only) ? only : undefined
  const arrive = (id: string, act: () => void) => {
    if (!menu || !environments) return
    act()
    if (environments.read().find((entry) => entry.id === id)?.sharedWindow) return
    environments.arriving = true
    menu.onSelect(id)
  }
  const part = ({ id, controller: from, device, other, ...list }: ListedEnvironment): SidebarPart => ({
    id,
    device,
    tabKey:
      props.workspace && (!other || other.sharedWindow)
        ? (sessionId) => props.workspace!.key(from, sessionId)
        : undefined,
    remote: from.source.draftScope !== undefined,
    canOperate: from.source.canOperate?.(),
    canManage: !!from.source.sessionArchive,
    readPreview: props.mobile ? undefined : previewReaderOf(from),
    projects: list.projects,
    sessions: list.sessions,
    readAtMs: list.readAtMs,
    backgroundTaskSessions: list.background,
    checkouts: list.checkouts,
    onCommand: other ? (command) => from.action(command, environments?.feedback(other)) : from.action,
    commandId: from.commandId,
    ...(other
      ? {
          renaming: change?.kind === 'rename' && change.list === other ? change.session.id : undefined,
          onRenameDone: () => environments?.edit(),
          onSelect: (session) => arrive(id, () => other.open(session)),
          onNew: (project) => arrive(id, () => other.draft(project)),
          sessionActions: sessionMenuActions(from, {
            writeText,
            otherComputer: id,
            openFork: (session) => arrive(id, () => other.open(session)),
            report: environments?.feedback(other),
            onRename: (session) => environments?.edit({ list: other, session, kind: 'rename' }),
            onDelete: (session) => {
              if (session.worktree) from.worktrees.previewDeletion(session.id)
              environments?.edit({ list: other, session, kind: 'delete' })
            }
          })
        }
      : {
          selected: props.selected,
          renaming: change?.kind === 'rename' && change.list.id === id ? change.session.id : props.renaming,
          onRenameDone:
            change?.kind === 'rename' && change.list.id === id ? () => environments?.edit() : props.onRenameDone,
          onSelect: props.onSelect,
          onNew: props.onNew,
          onAddProject: from.source.draftScope === undefined ? props.onAddProject : undefined,
          sessionActions: props.sessionActions
        })
  })
  const shown = lists.filter((list) => !chosen || list.id === chosen)
  const failed = failure && shown.find((list) => list.controller === failure.list.controller)
  const own = lists.find((list) => !list.other)!
  const others = shown.filter((list) => list.other)
  // Narrowed to another computer, the one on screen lists nothing and New session starts there.
  const filtered = shown.includes(own) ? undefined : part(shown[0]!)
  const ownPart = filtered
    ? { ...part({ ...own, sessions: [], projects: [] }), onNew: filtered.onNew, canOperate: filtered.canOperate }
    : part(own)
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
        extensions={props.extensions}
        onExtensions={props.onExtensions}
        archive={
          <>
            {failure && failed && (
              <ActionErrorNotice
                error={failed.device ? `${failed.device.name} · ${failure.message}` : failure.message}
                onDismiss={() => environments?.feedback(failure.list)()}
              />
            )}
            <ComputerArchive
              lists={shown}
              selected={shown.includes(own) ? props.selected : undefined}
              onOpen={(list, id) => {
                props.onOpenSession?.()
                const other = list.other
                if (other) arrive(list.id, () => other.open(id, true))
                else void controller.openArchived(id)
              }}
            />
          </>
        }
        view={preferences?.view}
        activityGrouping={preferences?.activityGrouping}
        cards={preferences?.cards}
        onViewChange={preferences ? (view) => chooseSidebar(owner, { view }) : undefined}
        onActivityGroupingChange={
          preferences ? (activityGrouping) => chooseSidebar(owner, { view: 'activity', activityGrouping }) : undefined
        }
        projectSort={preferences?.projectSort}
        onProjectSortChange={preferences ? (key, sort) => chooseProjectSort(owner, key, sort) : undefined}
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
  const lists = useMergedLists(controller, false)
  const environments = useContext(EnvironmentListsContext)
  const writeText = useContext(ClipboardWriter)
  const own = lists.find((item) => !item.other)!
  const projects = own.projects
  const archived = useSyncExternalStore(controller.selectedSession.subscribe, () => {
    const summary = controller.selectedSession.read().control?.summary
    return summary?.archive ? summary : undefined
  })
  const rows = new Map<string, SessionSummary>()
  const menus = new Map<string, () => SessionMenuActions>()
  const views = tabs.ids.map((key) => {
    const target = tabs.target(key)
    const list = lists.find((item) => item.controller === target?.root || item.id === target?.id) ?? own
    const id = target?.sessionId ?? draftTab
    const device =
      list.controller.source.draftScope === undefined
        ? undefined
        : list.other && list.device
          ? {
              ...list.device,
              remote: true,
              connection: list.device.online ? ('connected' as const) : ('offline' as const)
            }
          : computer
    const mapped = sessionTabs(
      [id],
      list.controller.sidebar.read().sessions,
      list === own ? archived : undefined,
      { backgroundTaskSessions: list.background, readAtMs: list.readAtMs },
      device
    )
    const row = mapped.rows.get(id)
    if (row && target) {
      rows.set(key, row)
      const entry = environments?.read().find((item) => item.controller === target.root)
      if (!entry || !list.other) menus.set(key, () => sessionActions(row))
      else
        menus.set(key, () =>
          sessionMenuActions(entry.controller, {
            writeText,
            otherComputer: entry.id,
            openFork: (session) => entry.open(session),
            report: controller.actionFeedback(),
            onRename: (session) => environments?.edit({ list: entry, session, kind: 'rename' }),
            onDelete: (session) => {
              if (session.worktree) entry.controller.worktrees.previewDeletion(session.id)
              environments?.edit({ list: entry, session, kind: 'delete' })
            }
          })(row)
        )
    }
    return { ...mapped.tabs[0]!, id: key, computer: device }
  })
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
        return row ? { view: { pinned: row.pinned, unread: row.unread }, actions: menus.get(sessionId)!() } : undefined
      }}
    />
  )
}
