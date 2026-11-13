import type { Project, SessionSummary } from '@/generated/contracts'
import type { ProjectColor, ProjectView, SessionRowView } from '@/components/session-list/session-list-view'

export function sessionRow(session: SessionSummary): Omit<SessionRowView, 'project'> {
  const pending = session.pendingRequests > 0
  const state = pending
    ? 'needs-approval'
    : session.latestTurnStatus === 'working' || session.latestTurnStatus === 'stopping'
      ? 'working'
      : session.latestTurnStatus === 'completed'
        ? 'done'
        : session.latestTurnStatus === 'failed'
          ? 'failed'
          : 'idle'
  return {
    title: session.title,
    unread: session.unread,
    state,
    timeLabel: relativeTime(session.lastActivityAtMs),
    childCount: 0,
    model: session.latestModelSelection.model,
    provider: { name: session.provider, mark: session.provider === 'Codex' ? 'codex' : undefined }
  }
}

function relativeTime(timestamp: number): string {
  const minutes = Math.max(0, Math.floor((Date.now() - timestamp) / 60_000))
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h`
  return `${Math.floor(hours / 24)}d`
}

const colors: ProjectColor[] = ['teal', 'violet', 'amber', 'rose', 'sky', 'lime', 'orange', 'fuchsia']
export function projectView(project: Project): ProjectView {
  let hash = 0
  for (const letter of project.id) hash = (hash * 31 + letter.charCodeAt(0)) >>> 0
  const words = project.name.trim().split(/\s+/)
  const initials =
    words.length > 1
      ? words
          .slice(0, 2)
          .map((word) => word[0])
          .join('')
      : project.name.slice(0, 2)
  return { id: project.id, name: project.name, initials, color: colors[hash % colors.length]! }
}

/** The displayed order is based on creation time, never the activity that updates the row. */
export function orderedSessions(sessions: SessionSummary[]) {
  return [...sessions].sort((a, b) => b.createdAtMs - a.createdAtMs || a.id.localeCompare(b.id))
}
export function orderedProjects(projects: Project[]) {
  return [...projects].sort(
    (a, b) => Number(b.pinned) - Number(a.pinned) || a.position - b.position || a.id.localeCompare(b.id)
  )
}
export function recentFolders(sessions: SessionSummary[]) {
  const folders = sessions.filter((s) => !s.projectId).sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs)
  return [...new Set(folders.map((s) => s.workspace))]
}
