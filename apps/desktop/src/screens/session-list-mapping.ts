import type { Project, SessionSummary, DraftState } from '@/generated/contracts'
import type { ProjectColor, ProjectView, SessionRowView } from '@/components/session-list/session-list-view'
import { draftTab } from '@/components/session-tabs/session-tabs'
import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { providerMark } from './provider-mapping'

export function sessionRow(
  session: SessionSummary,
  modelLabel: (model: string, providerInstance?: string) => string,
  now: number
): Omit<SessionRowView, 'project'> {
  const pending = session.pendingRequests > 0
  const state = pending
    ? session.pendingRequests > session.pendingQuestions
      ? 'needs-approval'
      : 'needs-answer'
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
    timeLabel: relativeTime(session.lastActivityAtMs, now),
    preview: session.latestTurnPreview ?? undefined,
    childCount: 0,
    model: modelLabel(session.latestModelSelection.model, session.providerInstance),
    provider: {
      name: session.provider,
      mark: session.provider === 'Codex' ? 'codex' : session.provider === 'Claude' ? 'claude' : undefined
    }
  }
}

function relativeTime(timestamp: number, now: number): string {
  const minutes = Math.max(0, Math.floor((now - timestamp) / 60_000))
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h`
  return `${Math.floor(hours / 24)}d`
}

const colors: ProjectColor[] = ['teal', 'violet', 'amber', 'rose', 'sky', 'lime', 'orange', 'fuchsia']
function colorHash(id: string) {
  let hash = 0
  for (const letter of id) hash = (hash * 31 + letter.charCodeAt(0)) >>> 0
  return hash
}
/**
 * Each Project keeps its hashed colour unless an earlier Project already holds it; then it takes
 * the next free one, so the groups stay apart by colour as in the design.
 */
function projectColor(project: Project, projects: Project[]): ProjectColor {
  const taken = new Set<ProjectColor>()
  for (const other of [...projects].sort((a, b) => a.id.localeCompare(b.id))) {
    const start = colorHash(other.id) % colors.length
    let index = start
    for (let step = 0; step < colors.length && taken.has(colors[index]!); step++)
      index = (start + step + 1) % colors.length
    if (other.id === project.id) return colors[index]!
    taken.add(colors[index]!)
  }
  return colors[colorHash(project.id) % colors.length]!
}
export function projectView(project: Project, projects: Project[]): ProjectView {
  // "ledger-api" reads as two words, as in the design's tiles (LA).
  const words = project.name
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean)
  const initials =
    words.length > 1
      ? words
          .slice(0, 2)
          .map((word) => word[0])
          .join('')
      : project.name.slice(0, 2)
  return { id: project.id, name: project.name, initials, color: projectColor(project, projects) }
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

/** The provider catalog names a model for display; an id the catalog no longer lists shows as itself. */
export function modelLabeller(setup: DraftState | null | undefined) {
  const models = setup?.availability?.models ?? []
  return (model: string) => models.find((candidate) => candidate.id === model)?.label ?? model
}

/** The window bar's tabs: each repeats the sidebar row's title after its provider's mark. */
export function sessionTabs(ids: string[], sessions: SessionSummary[]): SessionTabView[] {
  return ids.map((id) => {
    if (id === draftTab) return { id, title: 'New session', draft: true }
    const session = sessions.find((candidate) => candidate.id === id)
    return { id, title: session?.title ?? 'Session', provider: session ? providerMark(session.provider) : undefined }
  })
}
