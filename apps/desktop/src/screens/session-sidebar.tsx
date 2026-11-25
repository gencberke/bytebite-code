import { ComposeEditSquareIcon, PlusIcon } from '@/components/ui/icons'
import { memo, useEffect, useMemo, useState } from 'react'
import type { Command, Project, SessionSummary } from '@/generated/contracts'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { SidebarSearchButton } from '@/components/app-shell/sidebar-search-button'
import { SidebarViewToggle } from '@/components/app-shell/sidebar-view-toggle'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { RemoveProjectDialog } from '@/components/session-list/remove-project-dialog'
import { SessionContextMenu, SessionMenuButton, type SessionMenuActions } from '@/components/session-list/session-menu'
import { SessionRow } from '@/components/session-list/session-row'
import { sidebarLabels } from '@/components/session-list/session-list-wording'
import { IconButton } from '@/components/ui/icon-button'
import { sessionRow, sidebarProjects, sidebarSessions } from './session-list-mapping'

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
  /** The provider catalog's display name for a model id, when the catalog knows it. */
  modelLabel: (model: string, providerInstance?: string) => string
}

type SidebarSessionItemProps = {
  session: SessionSummary
  hasBackgroundTasks?: boolean
  model: string
  current: boolean
  underProject: boolean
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
    model,
    current,
    underProject,
    renaming,
    onSelect,
    onRenameDone,
    onCommand,
    commandId,
    sessionActions
  }: SidebarSessionItemProps) {
    const row = sessionRow(session, () => model, hasBackgroundTasks)
    const view = { pinned: session.pinned, unread: session.unread }
    const actions = sessionActions(session)
    return (
      <SessionContextMenu title={session.title} view={view} actions={actions}>
        <div
          data-session-row-id={session.id}
          data-session-state={
            session.pendingRequests || row.state === 'background' ? row.state : session.latestTurnStatus
          }
          data-unread={session.unread}
        >
          <SessionRow
            session={row}
            current={current}
            underProject={underProject}
            onSelect={() => onSelect(session.id)}
            renaming={renaming}
            onRenameCancel={onRenameDone}
            onRenameCommit={(title) => {
              void onCommand({ kind: 'renameSession', commandId: commandId(), sessionId: session.id, title }).then(
                onRenameDone
              )
            }}
            actions={<SessionMenuButton title={session.title} view={view} actions={actions} />}
          />
        </div>
      </SessionContextMenu>
    )
  },
  (previous, next) =>
    previous.session === next.session &&
    previous.hasBackgroundTasks === next.hasBackgroundTasks &&
    previous.model === next.model &&
    previous.current === next.current &&
    previous.underProject === next.underProject &&
    previous.renaming === next.renaming
)

/** Project view; collapse is deliberately local view state. */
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
  modelLabel,
  commandId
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
  useEffect(() => {
    if (selectedProjectId)
      setCollapsed((current) => {
        if (!current.has(selectedProjectId)) return current
        const next = new Set(current)
        next.delete(selectedProjectId)
        return next
      })
  }, [selected, selectedProjectId])
  useEffect(() => {
    if (renamingProjectId)
      setCollapsed((current) => {
        if (!current.has(renamingProjectId)) return current
        const next = new Set(current)
        next.delete(renamingProjectId)
        return next
      })
  }, [renaming, renamingProjectId])
  const groups = useMemo(() => sidebarProjects(projects), [projects])
  const { pinned, folders, byProject } = useMemo(() => sidebarSessions(sessions), [sessions])
  const renderSession = (session: SessionSummary, underProject = false) => (
    <SidebarSessionItem
      key={session.id}
      session={session}
      hasBackgroundTasks={backgroundTaskSessions?.has(session.id)}
      model={modelLabel(session.latestModelSelection.model, session.providerInstance)}
      current={selected === session.id}
      underProject={underProject}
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
          <SidebarViewToggle view="projects" />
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
      {pinned.length ? (
        <SessionSection label={sidebarLabels.pinned} count={pinned.length}>
          {pinned.map((session) => renderSession(session))}
        </SessionSection>
      ) : null}
      {groups.length ? (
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
      {folders.length ? (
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
