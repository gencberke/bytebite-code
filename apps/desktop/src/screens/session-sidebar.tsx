import { ComposeEditSquareIcon, PlusIcon } from '@/components/ui/icons'
import { memo, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { Command, Project, SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import type { ActivityOrder, SidebarView } from '@/app-source/sidebar-preferences-source'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle } from '@/components/app-shell/sidebar-view-toggle'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { RemoveProjectDialog } from '@/components/session-list/remove-project-dialog'
import { SessionContextMenu, SessionMenuButton, type SessionMenuActions } from '@/components/session-list/session-menu'
import { SessionCard } from '@/components/session-list/session-card'
import { SessionFocusKeeper } from '@/components/session-list/session-focus-keeper'
import { SessionRow } from '@/components/session-list/session-row'
import { sidebarLabels } from '@/components/session-list/session-list-wording'
import { IconButton } from '@/components/ui/icon-button'
import { PresentationClock } from '@/lib/presentation-clock'
import { activitySections, localDayStart } from './activity-sections'
import { sessionRow, sidebarProjects, sidebarSessions } from './session-list-mapping'
import { branchView } from './session-checkouts'
import type { ModelLabel } from './model-labels'

type Props = {
  commandId: () => string
  projects: Project[]
  sessions: SessionSummary[]
  backgroundTaskSessions?: ReadonlySet<string>
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Project) => void
  /** Absent while projects cannot be added. */
  onAddProject?: () => void
  sessionActions: (session: SessionSummary) => SessionMenuActions
  onCommand: (command: Command) => Promise<boolean>
  /** Projects unless Activity was chosen. */
  view?: SidebarView
  activityOrder?: ActivityOrder
  /** Absent while the view cannot be chosen: the toggle holds its place and says so. */
  onViewChange?: (view: SidebarView) => void
  /** The view toggle's right-click; choosing an order also shows Activity. */
  onActivityOrderChange?: (order: ActivityOrder) => void
  /** Each workspace's checkout, read while Activity shows; a card shows its branch. */
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
  /** Names a card's model; without it the card shows the model id. */
  modelLabel?: ModelLabel
}

type SidebarSessionItemProps = {
  session: SessionSummary
  hasBackgroundTasks?: boolean
  current: boolean
  underProject: boolean
  /** In Activity: a card with its Project, branch and model; `showStateLabel` in Needs you. */
  card?: { project?: Project; showStateLabel: boolean; checkout?: WorkspaceCheckout; model: string }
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
    session,
    hasBackgroundTasks,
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
    const row = sessionRow(session, hasBackgroundTasks)
    const view = { pinned: session.pinned, unread: session.unread }
    const actions = sessionActions(session)
    const menu = <SessionMenuButton title={session.title} view={view} actions={actions} />
    const rename = (title: string) => {
      void onCommand({ kind: 'renameSession', commandId: commandId(), sessionId: session.id, title }).then(onRenameDone)
    }
    return (
      <SessionContextMenu title={session.title} view={view} actions={actions}>
        <div
          data-session-row-id={session.id}
          data-session-state={
            session.pendingRequests || row.state === 'background' ? row.state : session.latestTurnStatus
          }
          data-unread={session.unread}
        >
          {card ? (
            <SessionCard
              session={{
                ...row,
                project: card.project && { id: card.project.id, name: card.project.name },
                branch: branchView(card.checkout),
                model: card.model
              }}
              showStateLabel={card.showStateLabel}
              current={current}
              onSelect={() => onSelect(session.id)}
              renaming={renaming}
              onRenameCancel={onRenameDone}
              onRenameCommit={rename}
              actions={menu}
            />
          ) : (
            <SessionRow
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
      </SessionContextMenu>
    )
  },
  (previous, next) =>
    previous.session === next.session &&
    previous.hasBackgroundTasks === next.hasBackgroundTasks &&
    previous.current === next.current &&
    previous.underProject === next.underProject &&
    !previous.card === !next.card &&
    previous.card?.project === next.card?.project &&
    previous.card?.showStateLabel === next.card?.showStateLabel &&
    previous.card?.checkout === next.card?.checkout &&
    previous.card?.model === next.card?.model &&
    previous.renaming === next.renaming
)

/** The local midnight that starts today, read on the minute clock so date groups turn over at midnight. */
function useTodayStart() {
  const clock = useContext(PresentationClock)
  const now = clock.getMinuteSnapshot ?? clock.getSnapshot ?? clock.now
  return useSyncExternalStore(clock.subscribeMinute ?? clock.subscribe, () => localDayStart(now()))
}

/**
 * Projects view or Activity view. Collapse is deliberately local view state, kept while Activity
 * shows, so a round trip returns the Projects the user left.
 */
export function SessionSidebar({
  projects,
  sessions,
  backgroundTaskSessions,
  selected,
  renaming,
  onRenameDone,
  onSelect,
  onNew,
  onAddProject,
  sessionActions,
  onCommand,
  commandId,
  view = 'projects',
  activityOrder = 'attention',
  onViewChange,
  onActivityOrderChange,
  checkouts,
  modelLabel
}: Props) {
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set())
  const [renamingProject, setRenamingProject] = useState<string>()
  const [removing, setRemoving] = useState<Project>()
  const selectedProjectId = useMemo(
    () => sessions.find((session) => session.id === selected)?.projectId,
    [sessions, selected]
  )
  const renamingProjectId = useMemo(
    () => sessions.find((session) => session.id === renaming)?.projectId,
    [sessions, renaming]
  )
  // A folded Project opens for a selection or rename begun in Projects; while Activity shows,
  // folded Projects stay folded, also when the user switches back (activity-view.md).
  const shownView = useRef(view)
  useEffect(() => {
    shownView.current = view
  }, [view])
  useEffect(() => {
    if (selectedProjectId && shownView.current !== 'activity')
      setCollapsed((current) => {
        if (!current.has(selectedProjectId)) return current
        const next = new Set(current)
        next.delete(selectedProjectId)
        return next
      })
  }, [selected, selectedProjectId])
  useEffect(() => {
    if (renamingProjectId && shownView.current !== 'activity')
      setCollapsed((current) => {
        if (!current.has(renamingProjectId)) return current
        const next = new Set(current)
        next.delete(renamingProjectId)
        return next
      })
  }, [renaming, renamingProjectId])
  const groups = useMemo(() => sidebarProjects(projects), [projects])
  const { pinned, folders, byProject } = useMemo(() => sidebarSessions(sessions), [sessions])
  const activity = view === 'activity'
  const todayStart = useTodayStart()
  const sections = useMemo(
    () => (activity ? activitySections(sessions, activityOrder, backgroundTaskSessions, todayStart) : []),
    [activity, sessions, activityOrder, backgroundTaskSessions, todayStart]
  )
  const projectsById = useMemo(() => new Map(projects.map((project) => [project.id, project])), [projects])
  const renderSession = (session: SessionSummary, underProject = false, card?: SidebarSessionItemProps['card']) => (
    <SidebarSessionItem
      key={session.id}
      session={session}
      hasBackgroundTasks={backgroundTaskSessions?.has(session.id)}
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
  return (
    <SidebarContent
      actions={
        <>
          <SidebarViewToggle
            view={view}
            onViewChange={onViewChange}
            activityOrder={activityOrder}
            onActivityOrderChange={onActivityOrderChange}
          />
          <SidebarSearchButton />
        </>
      }
      nav={
        <SidebarNavButton
          icon={ComposeEditSquareIcon}
          label={sidebarLabels.newSession}
          shortcut="new-session"
          current={!selected}
          onSelect={() => onNew()}
        />
      }
    >
      {activity ? (
        <SessionFocusKeeper>
          {sections.map((section) => (
            <SessionSection key={section.id} label={section.label} count={section.count}>
              {section.sessions.map((session) =>
                renderSession(session, false, {
                  project: session.projectId ? projectsById.get(session.projectId) : undefined,
                  showStateLabel: !!section.showStateLabel,
                  checkout: checkouts?.get(session.workspace),
                  model: modelLabel
                    ? modelLabel(session.latestModelSelection.model, session.providerInstance)
                    : session.latestModelSelection.model
                })
              )}
            </SessionSection>
          ))}
        </SessionFocusKeeper>
      ) : null}
      {!activity && pinned.length ? (
        <SessionSection label={sidebarLabels.pinned} count={pinned.length}>
          {pinned.map((session) => renderSession(session))}
        </SessionSection>
      ) : null}
      {!activity && groups.length ? (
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
            const move = (neighbor?: Project) => {
              if (neighbor)
                void onCommand({
                  kind: 'moveProject',
                  commandId: commandId(),
                  projectId: project.id,
                  position: neighbor.position
                })
            }
            return (
              <ProjectGroup
                key={project.id}
                project={view}
                expanded={expanded}
                onToggle={() =>
                  setCollapsed((current) => {
                    const next = new Set(current)
                    if (next.has(project.id)) next.delete(project.id)
                    else next.add(project.id)
                    return next
                  })
                }
                renaming={renamingProject === project.id}
                onRenameCancel={() => setRenamingProject(undefined)}
                onRenameCommit={(name) => {
                  void onCommand({ kind: 'renameProject', commandId: commandId(), projectId: project.id, name }).then(
                    () => setRenamingProject(undefined)
                  )
                }}
                onNewSession={() => onNew(project)}
                actions={{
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
                  onMoveUp: () => move(previous),
                  onMoveDown: () => move(next),
                  onRemove: () => setRemoving(project)
                }}
              >
                {expanded ? byProject.get(project.id)?.map((session) => renderSession(session, true)) : null}
              </ProjectGroup>
            )
          })}
        </SessionSection>
      ) : null}
      {!activity && folders.length ? (
        <SessionSection label={sidebarLabels.recents}>
          {folders.map((session) => renderSession(session))}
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
