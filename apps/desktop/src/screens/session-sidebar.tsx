import type { BackgroundActivity, BackgroundSessions } from '@/app-source/background-tasks-source'
import { foldedGroups, rememberFoldedGroups } from '@/app/project-preferences'
import { ComposeEditSquareIcon, GridIcon, PluginIcon, PlusIcon } from '@/components/ui/icons'
import { type ReactNode, memo, useEffect, useMemo, useRef, useState } from 'react'
import type { Command, Project, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import type { SidebarView } from '@/app-source/sidebar-preferences-source'
import { defaultActivityGrouping, type ActivityGrouping } from '@/lib/activity-grouping'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle } from '@/components/app-shell/sidebar-view-toggle'
import { MoreSessions, ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { RemoveProjectDialog } from '@/components/session-list/remove-project-dialog'
import { SessionGroupMenu, SessionMenuButton, type SessionMenuActions } from '@/components/session-list/session-menu'
import { SessionCard } from '@/components/session-list/session-card'
import { SessionFocusKeeper } from '@/components/session-list/session-focus-keeper'
import { SessionRow } from '@/components/session-list/session-row'
import type { SessionPreviewView } from '@/components/session-list/session-preview-view'
import { sidebarLabels } from '@/components/session-list/session-list-wording'
import { IconButton } from '@/components/ui/icon-button'
import { activitySections } from './activity-sections'
import { useTodayStart } from './use-today-start'
import {
  keepsListed,
  sessionRow,
  sessionShelf,
  shellTurnStatus,
  shelvedSessions,
  sidebarProjects,
  sidebarSessions
} from './session-list-mapping'
import { worktreeView } from './session-checkouts'

type Props = {
  readPreview?: SessionPreviewView['read']
  archive?: ReactNode
  remote?: boolean
  canOperate?: boolean
  mobile?: boolean
  mobileAccount?: ReactNode
  commandId: () => string
  projects: Project[]
  sessions: SessionSummary[]
  backgroundTaskSessions?: BackgroundSessions
  /** When this run saw each Session read; a read Done or Failed keeps its mark for a while after. */
  readAtMs?: Readonly<Record<string, number>>
  dashboard?: boolean
  onDashboard?: () => void
  extensions?: boolean
  onExtensions?: () => void
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onSearch?: () => void
  onNew: (project?: Project | null) => void
  /** Absent while projects cannot be added. */
  onAddProject?: () => void
  sessionActions: (session: SessionSummary) => SessionMenuActions
  onCommand: (command: Command) => Promise<boolean>
  /** Projects unless Activity was chosen. */
  view?: SidebarView
  activityGrouping?: ActivityGrouping
  /** Absent while the view cannot be chosen: the toggle holds its place and says so. */
  onViewChange?: (view: SidebarView) => void
  /** The view toggle's right-click; changing the grouping also shows Activity. */
  onActivityGroupingChange?: (grouping: ActivityGrouping) => void
  /** Each workspace's checkout, read while Activity shows; a card shows its worktree. */
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
}

type SidebarSessionItemProps = {
  readPreview?: SessionPreviewView['read']
  session: SessionSummary
  backgroundActivity?: BackgroundActivity
  readAtMs?: number
  current: boolean
  underProject: boolean
  /** In Activity: a three-line card with its Project and worktree. */
  card?: { project?: Project; checkout?: WorkspaceCheckout }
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
        data-session-row-id={session.id}
        data-session-state={
          session.pendingRequests || session.childRequests || agentsWork || row.state === 'background'
            ? row.state
            : turnStatus
        }
        data-unread={session.unread}
      >
        {card ? (
          <SessionCard
            preview={preview}
            session={{
              ...row,
              project: card.project && { id: card.project.id, name: card.project.name },
              branch: worktreeView(card.checkout)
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
    previous.readPreview === next.readPreview &&
    previous.session === next.session &&
    previous.backgroundActivity === next.backgroundActivity &&
    previous.readAtMs === next.readAtMs &&
    previous.current === next.current &&
    previous.underProject === next.underProject &&
    !previous.card === !next.card &&
    previous.card?.project === next.card?.project &&
    previous.card?.checkout === next.card?.checkout &&
    previous.renaming === next.renaming
)

/** Recents' key among the groups' shown counts and folds; Project ids key the rest. */
const recentsShelf = null

/** The foldable group that lists a Session in Projects view; undefined without the Session and for a pinned one. */
function groupOf(sessions: SessionSummary[], id: string | undefined): string | null | undefined {
  const session = id === undefined ? undefined : sessions.find((entry) => entry.id === id)
  return session && !session.pinned ? (session.projectId ?? recentsShelf) : undefined
}

/**
 * Projects view or Activity view. Folds are remembered on this device. How many Sessions each group
 * shows is deliberately local view state. Both are kept while Activity shows, so a round trip returns
 * the Projects the user left.
 */
export function SessionSidebar({
  readPreview,
  archive,
  remote,
  canOperate = true,
  mobile,
  mobileAccount,
  dashboard,
  onDashboard,
  extensions,
  onExtensions,
  projects,
  sessions,
  backgroundTaskSessions,
  readAtMs,
  selected,
  renaming,
  onRenameDone,
  onSelect,
  onNew,
  onSearch,
  onAddProject,
  sessionActions,
  onCommand,
  commandId,
  view = 'projects',
  activityGrouping = defaultActivityGrouping,
  onViewChange,
  onActivityGroupingChange,
  checkouts
}: Props) {
  const [collapsed, setCollapsed] = useState(() => (remote ? new Set<string | null>() : foldedGroups()))
  const projectsById = useMemo(() => new Map(projects.map((project) => [project.id, project])), [projects])
  useEffect(() => {
    if (remote) return
    const persisted =
      projectsById.size > 0 ? new Set([...collapsed].filter((key) => key === null || projectsById.has(key))) : collapsed
    rememberFoldedGroups(persisted)
  }, [collapsed, projectsById, remote])
  const [shelves, setShelves] = useState<ReadonlyMap<string | null, number>>(new Map())
  const [renamingProject, setRenamingProject] = useState<string>()
  const [removing, setRemoving] = useState<Project>()
  const selectedGroup = useMemo(() => groupOf(sessions, selected), [sessions, selected])
  const renamingGroup = useMemo(() => groupOf(sessions, renaming), [sessions, renaming])
  const unfold = (key: string | null) =>
    setCollapsed((current) => {
      if (!current.has(key)) return current
      const next = new Set(current)
      next.delete(key)
      return next
    })
  const toggle = (key: string | null) =>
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
  // Activity has its own ordering. Skip the creation-time sort and shelves while it is showing.
  const groups = useMemo(() => (activity ? [] : sidebarProjects(projects)), [activity, projects])
  const shelvesByProject = useMemo(() => (activity ? undefined : sidebarSessions(sessions)), [activity, sessions])
  const todayStart = useTodayStart()
  const sections = useMemo(
    () => (activity ? activitySections(sessions, activityGrouping, backgroundTaskSessions, todayStart) : []),
    [activity, sessions, activityGrouping, backgroundTaskSessions, todayStart]
  )
  const renderSession = (session: SessionSummary, underProject = false, card?: SidebarSessionItemProps['card']) => (
    <SidebarSessionItem
      readPreview={readPreview}
      key={session.id}
      session={session}
      backgroundActivity={backgroundTaskSessions?.get(session.id)}
      readAtMs={readAtMs?.[session.id]}
      current={selected === session.id}
      underProject={underProject}
      card={card}
      renaming={renaming === session.id}
      onSelect={onSelect}
      onRenameDone={onRenameDone}
      onCommand={onCommand}
      commandId={commandId}
      sessionActions={sessionActions}
    />
  )
  const renderGroup = (members: SessionSummary[], render: (session: SessionSummary) => ReactNode) =>
    members.length ? (
      <SessionGroupMenu
        resolve={(id) => {
          const session = members.find((member) => member.id === id)
          return session && { title: session.title, view: session, actions: sessionActions(session) }
        }}
      >
        {members.map(render)}
      </SessionGroupMenu>
    ) : null
  // A group lists its newest Sessions; the selected, the renamed and any waiting Session stay listed.
  const keep = (session: SessionSummary) =>
    session.id === selected || session.id === renaming || keepsListed(session, backgroundTaskSessions?.get(session.id))
  const showShelf = (key: string | null, shown: number) => setShelves((current) => new Map(current).set(key, shown))
  const renderShelf = (key: string | null, members: SessionSummary[], underProject = false) => {
    const shown = shelves.get(key) ?? sessionShelf.initial
    const { listed, more, nextShown, canShowLess } = shelvedSessions(members, shown, keep)
    return (
      <>
        {renderGroup(listed, (session) => renderSession(session, underProject))}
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
  return (
    <SidebarContent
      footer={archive}
      actions={
        <>
          <SidebarViewToggle
            view={view}
            onViewChange={onViewChange}
            activityGrouping={activityGrouping}
            onActivityGroupingChange={onActivityGroupingChange}
          />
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
      filter={mobileAccount}
      nav={
        mobile ? undefined : (
          <>
            {/* The launch page also holds the environment picker. */}
            <SidebarNavButton
              icon={ComposeEditSquareIcon}
              label={sidebarLabels.newSession}
              shortcut="new-session"
              current={!selected && !dashboard && !extensions}
              onSelect={() => onNew()}
            />
            {onDashboard && (
              <SidebarNavButton
                icon={GridIcon}
                label={sidebarLabels.dashboard}
                shortcut="dashboard"
                current={dashboard && !extensions}
                onSelect={onDashboard}
              />
            )}
            {onExtensions && (
              <SidebarNavButton
                icon={PluginIcon}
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
            <SessionSection key={section.id} label={section.label} count={section.count}>
              {renderGroup(section.sessions, (session) =>
                renderSession(session, false, {
                  project: session.projectId ? projectsById.get(session.projectId) : undefined,
                  checkout: worktreeOf(checkouts, session.workspace)
                })
              )}
            </SessionSection>
          ))}
        </SessionFocusKeeper>
      ) : null}
      {shelvesByProject?.pinned.length ? (
        <SessionSection label={sidebarLabels.pinned} count={shelvesByProject.pinned.length}>
          {renderGroup(shelvesByProject.pinned, (session) => renderSession(session))}
        </SessionSection>
      ) : null}
      {shelvesByProject && groups.length ? (
        <SessionSection
          label={sidebarLabels.projects}
          action={
            onAddProject ? (
              <IconButton size="xs" label={sidebarLabels.addProject} onClick={onAddProject}>
                <PlusIcon />
              </IconButton>
            ) : undefined
          }
        >
          {groups.map(({ project, view, previous, next }) => {
            const expanded = !collapsed.has(project.id)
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
                onToggle={() => toggle(project.id)}
                renaming={renamingProject === project.id}
                onRenameCancel={() => setRenamingProject(undefined)}
                onRenameCommit={(name) => {
                  void onCommand({ kind: 'renameProject', commandId: commandId(), projectId: project.id, name }).then(
                    () => setRenamingProject(undefined)
                  )
                }}
                onNewSession={canOperate ? () => onNew(project) : undefined}
                actions={
                  remote
                    ? undefined
                    : {
                        pinned: project.pinned,
                        onRename: () => setRenamingProject(project.id),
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
                        onRemove: () => setRemoving(project)
                      }
                }
              >
                {expanded ? renderShelf(project.id, shelvesByProject.byProject.get(project.id) ?? [], true) : null}
              </ProjectGroup>
            )
          })}
        </SessionSection>
      ) : null}
      {shelvesByProject ? (
        <SessionSection
          label={sidebarLabels.recents}
          expanded={!collapsed.has(recentsShelf)}
          onToggle={() => toggle(recentsShelf)}
          action={
            !remote && (
              <IconButton size="xs" label={sidebarLabels.newProjectless} onClick={() => onNew(null)}>
                <PlusIcon />
              </IconButton>
            )
          }
        >
          {collapsed.has(recentsShelf) ? null : renderShelf(recentsShelf, shelvesByProject.folders)}
        </SessionSection>
      ) : null}
      <RemoveProjectDialog
        open={!!removing}
        onOpenChange={(open) => {
          if (!open) setRemoving(undefined)
        }}
        name={removing?.name ?? ''}
        onConfirm={() => {
          if (removing) void onCommand({ kind: 'removeProject', commandId: commandId(), projectId: removing.id })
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
