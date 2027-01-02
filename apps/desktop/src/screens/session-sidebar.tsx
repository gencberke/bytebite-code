import type { BackgroundActivity, BackgroundSessions } from '@/app-source/background-tasks-source'
import { foldedGroups, rememberFoldedGroups } from '@/app/project-preferences'
import { BlocksIcon, ComposeEditSquareIcon, PlusIcon } from '@/components/ui/icons'
import {
  type ReactNode,
  memo,
  useContext,
  useEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
  useSyncExternalStore
} from 'react'
import type { Command, Project, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import type { SidebarView } from '@/app-source/sidebar-preferences-source'
import { defaultActivityGrouping, type ActivityGrouping } from '@/lib/activity-grouping'
import { defaultSessionCards, type SessionCardPreferences } from '@/lib/session-card-layout'
import { projectSortKey, type ProjectSort, type ProjectSortChoices } from '@/lib/project-sort'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle } from '@/components/app-shell/sidebar-view-toggle'
import {
  DeviceSection,
  MoreSessions,
  ProjectGroup,
  SessionSection
} from '@/components/session-list/session-list-groups'
import { RemoveProjectDialog } from '@/components/session-list/remove-project-dialog'
import { SessionGroupMenu, SessionMenuButton, type SessionMenuActions } from '@/components/session-list/session-menu'
import { SessionCard } from '@/components/session-list/session-card'
import { SessionFocusKeeper, sidebarRowId } from '@/components/session-list/session-focus-keeper'
import { SessionRow } from '@/components/session-list/session-row'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import type { ListMemory } from '@/lib/list-memory'
import type { SessionPreviewView } from '@/components/session-list/session-preview-view'
import { sidebarLabels } from '@/components/session-list/session-list-wording'
import { IconButton } from '@/components/ui/icon-button'
import { activityList, projectKey } from './activity-list'
import {
  activityKey,
  activityPreferences,
  keepOpened,
  keptSession,
  rememberFilters,
  toggleActivitySection
} from '@/app/activity-preferences'
import { ActivityNotice } from '@/components/app-shell/activity-notice'
import type { ActivityFilters } from '@/lib/activity-filters'
import { providerDisplayName } from './provider-mapping'
import { activityLabels } from '@/components/session-list/session-list-wording'
import { PresentationClock } from '@/lib/presentation-clock'
import { useTodayStart } from './use-today-start'
import {
  keepsListed,
  sessionRow,
  sessionShelf,
  shellTurnStatus,
  shelvedSessions,
  sidebarProjects,
  sidebarSessions,
  sortedProjectSessions
} from './session-list-mapping'
import { worktreeView } from './session-checkouts'

/** One computer's Sessions and what its rows can do. */
export type SidebarPart = {
  id?: string
  tabKey?: (id: string) => string
  /** Named once the list holds more than this computer. */
  device?: SessionDevice
  /** Another computer's Sessions, wherever they are shown. */
  remote?: boolean
  canOperate?: boolean
  canManage?: boolean
  readPreview?: SessionPreviewView['read']
  projects: Project[]
  sessions: SessionSummary[]
  backgroundTaskSessions?: BackgroundSessions
  /** When this run saw each Session read; a read Done or Failed keeps its mark for a while after. */
  readAtMs?: Readonly<Record<string, number>>
  /** Each workspace's checkout, read while Activity shows; a card shows its worktree. */
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Project | null) => void
  /** Absent while projects cannot be added. */
  onAddProject?: () => void
  sessionActions: (session: SessionSummary) => SessionMenuActions
  onCommand: (command: Command) => Promise<boolean>
  commandId: () => string
}

/** The computer on screen is the list's own part; `others` stand around it in a fixed order. */
type Props = SidebarPart & {
  others?: SidebarPart[]
  /** How many of the others come before the computer on screen. */
  before?: number
  /** Kept while the list mounts again for another computer. */
  memory?: ListMemory
  archive?: ReactNode
  mobile?: boolean
  mobileAccount?: ReactNode
  extensions?: boolean
  onExtensions?: () => void
  onSearch?: () => void
  /** Projects unless Activity was chosen. */
  view?: SidebarView
  activityGrouping?: ActivityGrouping
  /** How Activity draws its cards. */
  cards?: SessionCardPreferences
  /** Absent while the view cannot be chosen: the list shows Projects and offers no switch. */
  onViewChange?: (view: SidebarView) => void
  /** Changing the grouping also shows Activity. */
  onActivityGroupingChange?: (grouping: ActivityGrouping) => void
  /** The Projects that do not use the default order, by `projectSortKey`. */
  projectSort?: ProjectSortChoices
  /** Absent while the order cannot be saved. */
  onProjectSortChange?: (key: string, sort: ProjectSort) => void
}

type SidebarSessionItemProps = {
  /** Names the row in the list. Two computers can hold a Session with the same id. */
  rowId: string
  tabKey?: string
  /** It runs on a computer that is not on screen. */
  elsewhere: boolean
  canManage?: boolean
  readPreview?: SessionPreviewView['read']
  session: SessionSummary
  backgroundActivity?: BackgroundActivity
  readAtMs?: number
  current: boolean
  underProject: boolean
  /** In Activity: a card with its Project and worktree. `device` is there only when the card names it. */
  card?: { look: SessionCardPreferences; project?: Project; checkout?: WorkspaceCheckout; device?: SessionDevice }
  renaming: boolean
  onSelect: (id: string) => void
  onRenameDone: () => void
  onCommand: (command: Command) => Promise<boolean>
  commandId: () => string
  sessionActions: (session: SessionSummary) => SessionMenuActions
}

/** One memoized sidebar row so live updates to one Session do not re-render every other row. */
const SidebarSessionItem = memo(
  function SidebarSessionItem({
    rowId,
    tabKey,
    elsewhere,
    readPreview,
    session,
    backgroundActivity,
    readAtMs,
    current,
    underProject,
    card,
    renaming,
    onSelect,
    onRenameDone,
    onCommand,
    commandId,
    sessionActions
  }: SidebarSessionItemProps) {
    const row = { ...sessionRow(session, backgroundActivity), readAtMs }
    const preview =
      readPreview && !renaming
        ? {
            read: readPreview,
            id: session.id,
            model: session.latestModelSelection.model,
            state: row.state,
            lastActivityAtMs: row.lastActivityAtMs,
            turnStartedAtMs: session.latestTurnStartedAtMs
          }
        : undefined
    const view = { pinned: session.pinned, unread: session.unread }
    const actions = sessionActions(session)
    const menu = <SessionMenuButton title={session.title} view={view} actions={actions} />
    const rename = (title: string) => {
      void onCommand({ kind: 'renameSession', commandId: commandId(), sessionId: session.id, title }).then(onRenameDone)
    }
    const turnStatus = shellTurnStatus(session)
    // Agents can keep a Session working after its Turn; a Turn being stopped says so.
    const agentsWork = row.state === 'working' && turnStatus !== 'stopping'
    return (
      <div
        data-session-row-id={rowId}
        data-session-tab-key={tabKey}
        data-session-elsewhere={elsewhere || undefined}
        data-session-state={
          session.pendingRequests || session.childRequests || agentsWork || row.state === 'background'
            ? row.state
            : turnStatus
        }
        data-unread={session.unread}
      >
        {card ? (
          <SessionCard
            layout={card.look.layout}
            harness={card.look.harness}
            preview={preview}
            session={{
              ...row,
              project: card.project && { id: card.project.id, name: card.project.name },
              branch: worktreeView(card.checkout),
              device: card.device
            }}
            current={current}
            onSelect={() => onSelect(session.id)}
            renaming={renaming}
            onRenameCancel={onRenameDone}
            onRenameCommit={rename}
            onArchive={renaming ? undefined : actions.onArchive}
            actions={menu}
          />
        ) : (
          <SessionRow
            preview={preview}
            session={row}
            current={current}
            underProject={underProject}
            onSelect={() => onSelect(session.id)}
            renaming={renaming}
            onRenameCancel={onRenameDone}
            onRenameCommit={rename}
            actions={menu}
          />
        )}
      </div>
    )
  },
  (previous, next) =>
    previous.tabKey === next.tabKey &&
    previous.elsewhere === next.elsewhere &&
    previous.canManage === next.canManage &&
    previous.readPreview === next.readPreview &&
    previous.session === next.session &&
    previous.backgroundActivity === next.backgroundActivity &&
    previous.readAtMs === next.readAtMs &&
    previous.current === next.current &&
    previous.underProject === next.underProject &&
    !previous.card === !next.card &&
    previous.card?.look === next.card?.look &&
    previous.card?.project === next.card?.project &&
    previous.card?.checkout === next.card?.checkout &&
    previous.card?.device?.name === next.card?.device?.name &&
    previous.card?.device?.kind === next.card?.device?.kind &&
    previous.card?.device?.online === next.card?.device?.online &&
    previous.renaming === next.renaming
)

const unfiltered: ActivityFilters = {}

/** Recents' key among the groups' shown counts and folds; Project ids key the rest. */
const recentsShelf = null

/** The foldable group that lists a Session in Projects view; undefined without the Session and for a pinned one. */
function groupOf(sessions: SessionSummary[], id: string | undefined): string | null | undefined {
  const session = id === undefined ? undefined : sessions.find((entry) => entry.id === id)
  return session && !session.pinned ? (session.projectId ?? recentsShelf) : undefined
}

type GroupKey = string | null
/** This computer's keys are the ones its folds are saved under; another computer's carry its id. */
const groupKey = (part: SidebarPart, key: GroupKey): GroupKey => (part.remote ? `${part.id}/${key ?? ''}` : key)

/**
 * Projects view or Activity view. Folds are remembered on this device. How many Sessions each group
 * shows is deliberately local view state. Both are kept while Activity shows, so a round trip returns
 * the Projects the user left.
 */
export function SessionSidebar({
  others,
  before = 0,
  memory,
  archive,
  mobile,
  mobileAccount,
  extensions,
  onExtensions,
  onSearch,
  view = 'projects',
  activityGrouping: savedGrouping = defaultActivityGrouping,
  cards = defaultSessionCards,
  onViewChange,
  onActivityGroupingChange,
  projectSort,
  onProjectSortChange,
  ...own
}: Props) {
  const { sessions, selected, renaming, backgroundTaskSessions, canOperate = true, onNew } = own
  const parts = others ? [...others.slice(0, before), own, ...others.slice(before)] : [own]
  const local = parts.find((part) => !part.remote)
  const [collapsed, setCollapsed] = useState<ReadonlySet<GroupKey>>(
    () => memory?.collapsed ?? (local ? foldedGroups() : new Set())
  )
  const localProjects = local?.projects
  useEffect(() => {
    if (memory) memory.collapsed = collapsed
    if (!localProjects) return
    const known = new Set<GroupKey>(localProjects.map((project) => project.id))
    const mine = [...collapsed].filter((key) => !key?.includes('/'))
    rememberFoldedGroups(new Set(known.size ? mine.filter((key) => key === null || known.has(key)) : mine))
  }, [collapsed, localProjects, memory])
  const [shelves, setShelves] = useState<ReadonlyMap<GroupKey, number>>(() => memory?.shelves ?? new Map())
  useEffect(() => {
    if (memory) memory.shelves = shelves
  }, [shelves, memory])
  const [renamingProject, setRenamingProject] = useState<GroupKey>()
  const [removing, setRemoving] = useState<{ part: SidebarPart; project: Project }>()
  const ownGroup = (id: string | undefined) => {
    const group = groupOf(sessions, id)
    return group === undefined ? undefined : groupKey(own, group)
  }
  const selectedGroup = ownGroup(selected)
  const renamingGroup = ownGroup(renaming)
  const unfold = (key: GroupKey) =>
    setCollapsed((current) => {
      if (!current.has(key)) return current
      const next = new Set(current)
      next.delete(key)
      return next
    })
  const toggle = (key: GroupKey) =>
    setCollapsed((current) => {
      const next = new Set(current)
      if (!next.delete(key)) next.add(key)
      return next
    })
  // A folded group opens for a selection or rename begun in Projects; while Activity shows,
  // folded groups stay folded, also when the user switches back (activity-view.md).
  const shownView = useRef(view)
  useEffect(() => {
    shownView.current = view
  }, [view])
  // The list mounts again whenever a hidden sidebar shows; the Session already selected then is not a
  // new choice and leaves its group folded.
  const opened = useRef({ selected, selectedGroup })
  useEffect(() => {
    if (opened.current.selected === selected && opened.current.selectedGroup === selectedGroup) return
    opened.current = { selected, selectedGroup }
    if (selectedGroup !== undefined && shownView.current !== 'activity') unfold(selectedGroup)
  }, [selected, selectedGroup])
  useEffect(() => {
    if (renamingGroup !== undefined && shownView.current !== 'activity') unfold(renamingGroup)
  }, [renaming, renamingGroup])
  const activity = view === 'activity'
  const todayStart = useTodayStart()
  const clock = useContext(PresentationClock)
  const [expiryTick, refresh] = useReducer((value: number) => value + 1, 0)
  const store = activityPreferences()
  const preferences = useSyncExternalStore(store.subscribe, store.read)
  // A phone narrows its list by computer alone and always shows both groupings.
  const filters = mobile ? unfiltered : preferences.filters
  const activityGrouping = mobile ? defaultActivityGrouping : savedGrouping
  const kept = keptSession(preferences, own.id, selected)
  const options = useMemo(() => {
    // The view button offers the filters in Projects too.
    if (mobile) return {}
    const inputs = [...(others ?? [])]
    inputs.splice(before, 0, own)
    const providers = new Set<string>()
    const environment = inputs.map((part) => ({
      id: part.id || 'local',
      label: part.device?.name ?? activityLabels.local,
      laptop: part.device?.kind === 'laptop'
    }))
    const project = inputs.flatMap((part) => {
      for (const session of part.sessions) providers.add(session.provider)
      return part.projects.map((item) => ({
        id: projectKey(part.id, item.id),
        label: part.device ? item.name + ' · ' + part.device.name : item.name
      }))
    })
    project.push({ id: 'none', label: activityLabels.withoutProject })
    return {
      environment,
      project,
      provider: [...providers].sort().map((id) => ({ id, label: providerDisplayName(id) }))
    }
  }, [mobile, own.id, own.device, own.projects, sessions, others, before])
  const {
    sections,
    owners: cardOwners,
    nextExpiry,
    hidden
  } = useMemo(() => {
    if (!activity)
      return { sections: [], owners: new Map<SessionSummary, SidebarPart>(), hidden: 0, nextExpiry: undefined }
    return activityList(own, others, activityGrouping, filters, todayStart, clock.now(), kept)
  }, [
    activity,
    sessions,
    others,
    activityGrouping,
    filters,
    kept,
    backgroundTaskSessions,
    own.id,
    own.checkouts,
    own.readAtMs,
    todayStart,
    clock,
    expiryTick
  ])
  // A Session opened another way, such as from a tab, is kept too once the filtered list shows it.
  const openListed = sections.some((section) =>
    section.sessions.some((session) => session.id === selected && !cardOwners.has(session))
  )
  useEffect(() => {
    if (openListed && selected !== undefined) keepOpened(activityKey(own.id, selected))
  }, [openListed, selected, own.id, filters])
  // Share the icon clock, but regroup only when the next relevant read mark fades.
  useEffect(() => {
    if (nextExpiry === undefined) return
    const check = () => {
      if (clock.now() >= nextExpiry) refresh()
    }
    check()
    return clock.subscribe(check)
  }, [clock, nextExpiry])
  const rowId = (part: SidebarPart, session: SessionSummary) =>
    sidebarRowId(session.id, part === own ? undefined : part.id)
  const renderSession = (
    part: SidebarPart,
    session: SessionSummary,
    underProject = false,
    card?: SidebarSessionItemProps['card']
  ) => (
    <SidebarSessionItem
      readPreview={part.readPreview}
      key={rowId(part, session)}
      rowId={rowId(part, session)}
      tabKey={part.tabKey?.(session.id)}
      elsewhere={part !== own}
      canManage={part.canManage}
      session={session}
      backgroundActivity={part.backgroundTaskSessions?.get(session.id)}
      readAtMs={part.readAtMs?.[session.id]}
      current={part.selected === session.id}
      underProject={underProject}
      card={card}
      renaming={part.renaming === session.id}
      onSelect={(id) => {
        if (card) keepOpened(activityKey(part.id, id))
        part.onSelect(id)
      }}
      onRenameDone={part.onRenameDone}
      onCommand={part.onCommand}
      commandId={part.commandId}
      sessionActions={part.sessionActions}
    />
  )
  const renderGroup = (
    members: SessionSummary[],
    owner: (session: SessionSummary) => SidebarPart,
    render: (session: SessionSummary) => ReactNode
  ) =>
    members.length ? (
      <SessionGroupMenu
        resolve={(id) => {
          const session = members.find((member) => rowId(owner(member), member) === id)
          return session && { title: session.title, view: session, actions: owner(session).sessionActions(session) }
        }}
      >
        {members.map(render)}
      </SessionGroupMenu>
    ) : null
  const showShelf = (key: GroupKey, shown: number) => setShelves((current) => new Map(current).set(key, shown))
  const renderShelf = (part: SidebarPart, id: GroupKey, members: SessionSummary[], underProject = false) => {
    const key = groupKey(part, id)
    const shown = shelves.get(key) ?? sessionShelf.initial
    // A group lists the first Sessions of its order; the selected, the renamed and any waiting Session stay listed.
    const { listed, more, nextShown, canShowLess } = shelvedSessions(
      members,
      shown,
      (session) =>
        session.id === part.selected ||
        session.id === part.renaming ||
        keepsListed(session, part.backgroundTaskSessions?.get(session.id))
    )
    return (
      <>
        {renderGroup(
          listed,
          () => part,
          (session) => renderSession(part, session, underProject)
        )}
        {more || canShowLess ? (
          <MoreSessions
            more={more}
            canShowLess={canShowLess}
            underProject={underProject}
            onShowMore={() => showShelf(key, nextShown)}
            onShowLess={() => showShelf(key, sessionShelf.initial)}
          />
        ) : null}
      </>
    )
  }
  const renderProjects = (part: SidebarPart) => {
    const { remote, onCommand, commandId } = part
    const groups = sidebarProjects(part.projects)
    const shelved = sidebarSessions(part.sessions)
    const recents = groupKey(part, recentsShelf)
    return (
      <>
        {shelved.pinned.length ? (
          <SessionSection label={sidebarLabels.pinned} count={shelved.pinned.length}>
            {renderGroup(
              shelved.pinned,
              () => part,
              (session) => renderSession(part, session)
            )}
          </SessionSection>
        ) : null}
        {groups.length || part.onAddProject ? (
          <SessionSection
            label={sidebarLabels.projects}
            action={
              part.onAddProject && (
                <IconButton size="xs" label={sidebarLabels.addProject} className="-mr-1.5" onClick={part.onAddProject}>
                  <PlusIcon />
                </IconButton>
              )
            }
          >
            {groups.map(({ project, view, previous, next }) => {
              const key = groupKey(part, project.id)
              const expanded = !collapsed.has(key)
              const sortKey = projectSortKey(project.id, remote ? (part.id ?? '') : undefined)
              const sort = projectSort?.[sortKey] ?? 'created'
              const move = (neighbor: Project) =>
                void onCommand({
                  kind: 'moveProject',
                  commandId: commandId(),
                  projectId: project.id,
                  position: neighbor.position
                })
              return (
                <ProjectGroup
                  key={project.id}
                  project={view}
                  expanded={expanded}
                  onToggle={() => toggle(key)}
                  renaming={renamingProject === key}
                  onRenameCancel={() => setRenamingProject(undefined)}
                  onRenameCommit={(name) => {
                    void onCommand({ kind: 'renameProject', commandId: commandId(), projectId: project.id, name }).then(
                      () => setRenamingProject(undefined)
                    )
                  }}
                  onNewSession={part.canOperate === false ? undefined : () => part.onNew(project)}
                  // A phone shows a row's buttons at rest, so it keeps the saved order without a menu for it.
                  sort={
                    mobile || !onProjectSortChange
                      ? undefined
                      : { value: sort, onChange: (next) => onProjectSortChange(sortKey, next) }
                  }
                  actions={
                    remote
                      ? undefined
                      : {
                          pinned: project.pinned,
                          onRename: () => setRenamingProject(key),
                          onPin: () => {
                            void onCommand({
                              kind: 'pinProject',
                              commandId: commandId(),
                              projectId: project.id,
                              pinned: !project.pinned
                            })
                          },
                          onMoveUp: previous && (() => move(previous)),
                          onMoveDown: next && (() => move(next)),
                          onRemove: () => setRemoving({ part, project })
                        }
                  }
                >
                  {expanded
                    ? renderShelf(
                        part,
                        project.id,
                        sortedProjectSessions(shelved.byProject.get(project.id) ?? [], sort),
                        true
                      )
                    : null}
                </ProjectGroup>
              )
            })}
          </SessionSection>
        ) : null}
        {parts.length === 1 || shelved.folders.length || !remote ? (
          <SessionSection
            label={sidebarLabels.recents}
            expanded={!collapsed.has(recents)}
            onToggle={() => toggle(recents)}
            action={
              !remote && (
                <IconButton
                  size="xs"
                  label={sidebarLabels.newProjectless}
                  className="-mr-1.5"
                  onClick={() => part.onNew(null)}
                >
                  <PlusIcon />
                </IconButton>
              )
            }
          >
            {collapsed.has(recents) ? null : renderShelf(part, recentsShelf, shelved.folders)}
          </SessionSection>
        ) : null}
      </>
    )
  }
  return (
    <SidebarContent
      footer={archive}
      memory={memory}
      actions={
        <>
          {onViewChange && (
            <SidebarViewToggle
              view={view}
              onViewChange={onViewChange}
              settings={
                mobile || !onActivityGroupingChange
                  ? undefined
                  : {
                      grouping: activityGrouping,
                      onGroupingChange: onActivityGroupingChange,
                      filters,
                      options,
                      onFiltersChange: rememberFilters
                    }
              }
            />
          )}
          <SidebarSearchButton onOpen={onSearch} />
          {mobile && canOperate && (
            <IconButton
              label={sidebarLabels.newSession}
              className="text-sidebar-secondary-foreground"
              onClick={() => onNew()}
            >
              <PlusIcon />
            </IconButton>
          )}
        </>
      }
      title={mobile ? sidebarLabels.sessions : undefined}
      filter={mobileAccount && <div className="flex shrink-0 flex-col px-2 pb-2">{mobileAccount}</div>}
      nav={
        mobile ? undefined : (
          <>
            {/* The launch page also holds the environment picker. */}
            <SidebarNavButton
              icon={ComposeEditSquareIcon}
              label={sidebarLabels.newSession}
              shortcut="new-session"
              current={!selected && !extensions}
              onSelect={() => onNew()}
            />
            {onExtensions && (
              <SidebarNavButton
                icon={BlocksIcon}
                label={sidebarLabels.extensions}
                current={extensions}
                onSelect={onExtensions}
              />
            )}
          </>
        )
      }
    >
      {activity ? (
        <SessionFocusKeeper>
          {sections.map((section) => (
            <SessionSection
              key={section.id}
              label={section.label}
              count={section.count}
              cards={cards.layout !== 'compact'}
              expanded={!preferences.folded.includes(section.id)}
              onToggle={() => toggleActivitySection(section.id)}
            >
              {renderGroup(
                section.sessions,
                (session) => cardOwners.get(session) ?? own,
                (session) => {
                  const part = cardOwners.get(session) ?? own
                  return renderSession(part, session, false, {
                    project: part.projects.find((project) => project.id === session.projectId),
                    checkout: worktreeOf(part.checkouts, session.workspace),
                    look: cards,
                    device: cards.computerNames === 'every' || part.remote ? part.device : undefined
                  })
                }
              )}
            </SessionSection>
          ))}
          <ActivityNotice
            hidden={hidden}
            empty={!sections.length && Object.keys(filters).length > 0}
            onClear={() => rememberFilters({})}
          />
        </SessionFocusKeeper>
      ) : parts.length === 1 ? (
        renderProjects(own)
      ) : (
        parts.map((part) =>
          part.device && (part === own || part.projects.length || part.sessions.length) ? (
            <DeviceSection key={part.id} device={part.device}>
              {renderProjects(part)}
            </DeviceSection>
          ) : null
        )
      )}
      <RemoveProjectDialog
        open={!!removing}
        onOpenChange={(open) => {
          if (!open) setRemoving(undefined)
        }}
        name={removing?.project.name ?? ''}
        onConfirm={() => {
          if (!removing) return
          const { part, project } = removing
          void part.onCommand({ kind: 'removeProject', commandId: part.commandId(), projectId: project.id })
        }}
      />
    </SidebarContent>
  )
}

/** Only a worktree reaches a card, so a branch switch in a plain checkout renders no card again. */
function worktreeOf(checkouts: ReadonlyMap<string, WorkspaceCheckout> | undefined, workspace: string) {
  const checkout = checkouts?.get(workspace)
  return checkout?.isWorktree ? checkout : undefined
}
