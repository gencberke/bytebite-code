import type { Project, SessionSummary, DraftState } from '@/generated/contracts'
import type { ProjectColor, ProjectView, SessionRowView } from '@/components/session-list/session-list-view'
import { draftTab } from '@/components/session-tabs/session-tabs'
import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { draftTabTitle, unknownSessionTabTitle } from '@/components/session-tabs/session-tab-wording'
import { providerMark } from './provider-mapping'

export function sessionRow(
  session: SessionSummary,
  modelLabel: (model: string, providerInstance?: string) => string
): Omit<SessionRowView, 'project' | 'timeLabel'> & { lastActivityAtMs: number } {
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
    lastActivityAtMs: session.lastActivityAtMs,
    preview: session.latestTurnPreview ?? undefined,
    childCount: 0,
    model: modelLabel(session.latestModelSelection.model, session.providerInstance),
    provider: {
      name: session.provider,
      mark: session.provider === 'Codex' ? 'codex' : session.provider === 'Claude' ? 'claude' : undefined
    }
  }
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
export function projectViews(projects: Project[]): ProjectView[] {
  const assigned = new Map<string, ProjectColor>()
  const taken = new Set<ProjectColor>()
  for (const project of [...projects].sort((a, b) => a.id.localeCompare(b.id))) {
    const start = colorHash(project.id) % colors.length
    let index = start
    if (taken.size < colors.length) {
      while (taken.has(colors[index]!)) index = (index + 1) % colors.length
      taken.add(colors[index]!)
    }
    assigned.set(project.id, colors[index]!)
  }
  return projects.map((project) => projectView(project, assigned.get(project.id)!))
}

function projectView(project: Project, color: ProjectColor): ProjectView {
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
  return { id: project.id, name: project.name, initials, color }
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
export function sidebarProjects(projects: Project[]) {
  const ordered = orderedProjects(projects)
  const views = projectViews(ordered)
  return ordered.map((project, index) => {
    const previous = ordered[index - 1]
    const next = ordered[index + 1]
    return {
      project,
      view: views[index]!,
      previous: previous?.pinned === project.pinned ? previous : undefined,
      next: next?.pinned === project.pinned ? next : undefined
    }
  })
}

export function sidebarSessions(sessions: SessionSummary[]) {
  const pinned: SessionSummary[] = []
  const folders: SessionSummary[] = []
  const byProject = new Map<string, SessionSummary[]>()
  for (const session of orderedSessions(sessions)) {
    if (session.pinned) pinned.push(session)
    else if (!session.projectId) folders.push(session)
    else {
      const members = byProject.get(session.projectId)
      if (members) members.push(session)
      else byProject.set(session.projectId, [session])
    }
  }
  return { pinned, folders, byProject }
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

/** The window bar's tabs and their menu rows, without sorting or indexing closed Sessions. */
export function sessionTabs(ids: string[], sessions: SessionSummary[]) {
  const remaining = new Set(ids)
  remaining.delete(draftTab)
  const rows = new Map<string, SessionSummary>()
  if (remaining.size)
    for (const session of sessions) {
      const { id } = session
      if (!remaining.delete(id)) continue
      rows.set(id, session)
      if (!remaining.size) break
    }
  const tabs = ids.map((id): SessionTabView => {
    if (id === draftTab) return { id, title: draftTabTitle, draft: true }
    const session = rows.get(id)
    return {
      id,
      title: session?.title ?? unknownSessionTabTitle,
      provider: session ? providerMark(session.provider) : undefined
    }
  })
  return { tabs, rows }
}
