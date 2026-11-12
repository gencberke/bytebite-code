import { Ellipsis } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { Command, Project, SessionSummary } from '@/generated/contracts'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import {
  SessionContextMenu,
  SessionDropdownMenuItems,
  type SessionMenuActions
} from '@/components/session-list/session-menu'
import { SessionRow } from '@/components/session-list/session-row'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { orderedProjects, orderedSessions, projectView, sessionRow } from './session-list-mapping'

type Props = {
  projects: Project[]
  sessions: SessionSummary[]
  selected?: string
  renaming?: string
  onRenameDone: () => void
  onSelect: (id: string) => void
  onNew: (project?: Project) => void
  sessionActions: (session: SessionSummary) => SessionMenuActions
  onCommand: (command: Command) => Promise<boolean>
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
  sessionActions,
  onCommand
}: Props) {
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
  const commandId = () => crypto.randomUUID()
  const renderSession = (session: SessionSummary, underProject = false) => {
    const view = { pinned: session.pinned, unread: session.unread }
    const actions = sessionActions(session)
    return (
      <SessionContextMenu key={session.id} title={session.title} view={view} actions={actions}>
        <div
          data-session-row-id={session.id}
          data-session-state={session.pendingRequests ? 'needs-approval' : session.latestTurnStatus}
          data-unread={session.unread}
        >
          <SessionRow
            session={sessionRow(session)}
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
            actions={
              <DropdownMenu modal={false}>
                <DropdownMenuTrigger asChild>
                  <Button variant="ghost" size="icon-xs" aria-label={`Session actions: ${session.title}`}>
                    <Ellipsis />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <SessionDropdownMenuItems view={view} actions={actions} />
                </DropdownMenuContent>
              </DropdownMenu>
            }
          />
        </div>
      </SessionContextMenu>
    )
  }
  return (
    <div className="flex min-h-0 flex-col gap-2 overflow-y-auto p-1.5">
      <Button variant="ghost" onClick={() => onNew()} data-current={!selected}>
        New session
      </Button>
      {pinned.length ? (
        <SessionSection label="Pinned" count={pinned.length}>
          {pinned.map((session) => renderSession(session))}
        </SessionSection>
      ) : null}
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
            project={projectView(project)}
            count={members.length}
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
              void onCommand({ kind: 'renameProject', commandId: commandId(), projectId: project.id, name }).then(() =>
                setRenamingProject(undefined)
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
      {folders.map((session) => renderSession(session))}
      {!sessions.length && !projects.length ? (
        <p className="px-2 text-xs text-sidebar-secondary-foreground">No sessions yet</p>
      ) : null}
      <Dialog
        open={!!removing}
        onOpenChange={(open) => {
          if (!open) setRemoving(undefined)
        }}
      >
        <DialogContent showCloseButton={false}>
          <DialogHeader>
            <DialogTitle>Remove “{removing?.name}”?</DialogTitle>
            <DialogDescription>Sessions remain in their folder. No workspace files are removed.</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setRemoving(undefined)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (removing)
                  void onCommand({ kind: 'removeProject', commandId: commandId(), projectId: removing.id }).then(() =>
                    setRemoving(undefined)
                  )
              }}
            >
              Remove
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
