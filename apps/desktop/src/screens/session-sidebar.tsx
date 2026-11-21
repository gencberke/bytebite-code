import { Plus, SquarePen } from 'lucide-react'
import { useEffect, useState } from 'react'
import { usePresentationTime } from '@/lib/presentation-clock'
import type { Command, Project, SessionSummary } from '@/generated/contracts'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SidebarNavButton } from '@/components/app-shell/sidebar-nav-button'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import { RemoveProjectDialog } from '@/components/session-list/remove-project-dialog'
import { SessionContextMenu, SessionMenuButton, type SessionMenuActions } from '@/components/session-list/session-menu'
import { SessionRow } from '@/components/session-list/session-row'
import { sidebarLabels } from '@/components/session-list/session-list-wording'
import { IconButton } from '@/components/ui/icon-button'
import { orderedProjects, orderedSessions, projectView, sessionRow } from './session-list-mapping'

type Props = {
  commandId: () => string
  projects: Project[]
  sessions: SessionSummary[]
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

/** Project view; collapse is deliberately local view state. */
export function SessionSidebar({
  projects,
  sessions,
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
  const now = usePresentationTime()
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set())
  const [renamingProject, setRenamingProject] = useState<string>()
  const [removing, setRemoving] = useState<Project>()
  const selectedProjectId = sessions.find((session) => session.id === selected)?.projectId
  const renamingProjectId = sessions.find((session) => session.id === renaming)?.projectId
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
  const ordered = orderedSessions(sessions)
  const groups = orderedProjects(projects)
  const pinned = ordered.filter((s) => s.pinned)
  const folders = ordered.filter((s) => !s.pinned && !s.projectId)
  const renderSession = (session: SessionSummary, underProject = false) => {
    const row = sessionRow(session, modelLabel, now)
    const view = { pinned: session.pinned, unread: session.unread }
    const actions = sessionActions(session)
    return (
      <SessionContextMenu key={session.id} title={session.title} view={view} actions={actions}>
        <div
          data-session-row-id={session.id}
          data-session-state={session.pendingRequests ? row.state : session.latestTurnStatus}
          data-unread={session.unread}
        >
          <SessionRow
            session={row}
            current={selected === session.id}
            underProject={underProject}
            onSelect={() => onSelect(session.id)}
            renaming={renaming === session.id}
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
  }
  return (
    <SidebarContent
      nav={
        <SidebarNavButton
          icon={SquarePen}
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
                <Plus />
              </IconButton>
            ) : undefined
          }
        >
          {groups.map((project) => {
            const members = ordered.filter((session) => session.projectId === project.id)
            const peers = groups.filter((candidate) => candidate.pinned === project.pinned)
            const index = peers.findIndex((candidate) => candidate.id === project.id)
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
                project={projectView(project, projects)}
                expanded={!collapsed.has(project.id)}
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
                  onMoveUp: () => move(peers[index - 1]),
                  onMoveDown: () => move(peers[index + 1]),
                  onRemove: () => setRemoving(project)
                }}
              >
                {members.filter((session) => !session.pinned).map((session) => renderSession(session, true))}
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
