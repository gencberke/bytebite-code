import type { Project, SessionSummary, DraftState } from '@/generated/contracts'
import type { ProjectView, SessionRowView, SessionState } from '@/components/session-list/session-list-view'
import { draftTab } from '@/components/session-tabs/session-tabs'
import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { draftTabTitle, unknownSessionTabTitle } from '@/components/session-tabs/session-tab-wording'
import { providerMark } from './provider-mapping'

/**
 * The state a Session's row, card and tab show, most pressing first: a Request waiting on the
 * user, a Turn at work, a held queue whose messages wait for Resume (after Stop, a failure or a
 * restart, D-51), a failed Turn, background tasks, a finished Turn.
 */
function sessionState(session: SessionSummary, hasBackgroundTasks?: boolean): SessionState {
  if (session.pendingRequests > 0)
    return session.pendingRequests > session.pendingQuestions ? 'needs-approval' : 'needs-answer'
  if (session.latestTurnStatus === 'working' || session.latestTurnStatus === 'stopping') return 'working'
  if (session.queue.paused && session.queue.entries.length > 0) return 'paused'
  if (session.latestTurnStatus === 'failed') return 'failed'
  if (hasBackgroundTasks) return 'background'
  return session.latestTurnStatus === 'completed' ? 'done' : 'idle'
}

export function sessionRow(
  session: SessionSummary,
  hasBackgroundTasks?: boolean
): Omit<SessionRowView, 'project' | 'timeLabel'> & { lastActivityAtMs: number } {
  const state = sessionState(session, hasBackgroundTasks)
  return {
    title: session.title,
    unread: session.unread,
    state,
    lastActivityAtMs: session.lastActivityAtMs,
    preview: session.latestTurnPreview ?? undefined,
    childCount: 0,
    provider: providerMark(session.provider)
  }
}

export function projectViews(projects: Project[]): ProjectView[] {
  return projects.map((project) => ({ id: project.id, name: project.name }))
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

/**
 * The window bar's tabs and their menu rows, without sorting or indexing closed Sessions. A tab
 * carries its Session's state as the sidebar row works it out. `archived` is an archived Session
 * open to read: its tab keeps its title but offers no menu.
 */
export function sessionTabs(
  ids: string[],
  sessions: SessionSummary[],
  archived?: SessionSummary,
  sidebar: { backgroundTaskSessions?: ReadonlySet<string>; readAtMs?: Readonly<Record<string, number>> } = {}
) {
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
    const session = rows.get(id) ?? (archived?.id === id ? archived : undefined)
    if (!session) return { id, title: unknownSessionTabTitle }
    const { state, unread, lastActivityAtMs } = sessionRow(session, sidebar.backgroundTaskSessions?.has(id))
    return {
      id,
      title: session.title,
      provider: providerMark(session.provider),
      activity: { state, unread, lastActivityAtMs, readAtMs: sidebar.readAtMs?.[id] }
    }
  })
  return { tabs, rows }
}
