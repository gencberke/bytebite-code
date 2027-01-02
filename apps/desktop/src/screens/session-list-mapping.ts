import type { BackgroundActivity, BackgroundSessions } from '@/app-source/background-tasks-source'
import { providerRemovedReasons, type Project, type SessionSummary, type DraftState } from '@/generated/contracts'
import type { SessionComputer } from '@/components/remote/session-computer'
import type { ProjectView, SessionRowView, SessionState } from '@/components/session-list/session-list-view'
import { draftTab } from '@/components/session-tabs/session-tabs'
import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { draftTabTitle, unknownSessionTabTitle } from '@/components/session-tabs/session-tab-wording'
import type { ProjectSort } from '@/lib/project-sort'
import { plainReply } from '@/lib/plain-reply'
import { providerMark } from './provider-mapping'
import { automaticCompaction } from './compaction-notice-mapping'

/**
 * The latest Turn's status as the shell shows it. The app's own compaction is silent there unless
 * it fails (GEN-73): while it runs or after it ends, the Session shows as the Turn before it left it.
 */
export function shellTurnStatus(session: Pick<SessionSummary, 'latestTurnStatus' | 'latestTurnCompaction'>) {
  return automaticCompaction(session.latestTurnCompaction) && session.latestTurnStatus !== 'failed'
    ? 'completed'
    : session.latestTurnStatus
}

/**
 * The state a Session's row, card and tab show, most pressing first: a Request waiting on the
 * user, a Turn at work, a limit or unread failure, a held queue whose messages wait for Resume (after Stop or a restart, D-51),
 * provider or delegated agents still running (Working too, though the Turn ended), a finished Turn.
 */
export function sessionState(session: SessionSummary, backgroundActivity?: BackgroundActivity): SessionState {
  if (session.pendingRequests > 0)
    return session.pendingRequests > session.pendingQuestions ? 'needs-approval' : 'needs-answer'
  // A delegated child's Request is shown and answered in its parent, which waits on it (GEN-69).
  const children = session.childRequests ?? []
  if (children.length)
    return children.some((child) => child.requests > child.questions) ? 'needs-approval' : 'needs-answer'
  const status = shellTurnStatus(session)
  if (status === 'working' || status === 'stopping') return 'working'
  // A usage limit waits on time, not on a fix (GEN-72).
  if (status === 'failed' && session.limit) return 'limited'
  if (status === 'failed' && session.unread) return 'failed'
  if (session.queue.paused && session.queue.entries.length > 0) return 'paused'
  if (status === 'failed') return 'failed'
  // The Session's work goes on while its agents run, whichever Session they run in (GEN-319).
  if (backgroundActivity?.hasAgent || session.runningDelegatedTasks) return 'working'
  // A queued follow-up still has work to do. A preview left open on its own does not.
  if (backgroundActivity?.hasCommand && session.queue.entries.length > 0) return 'background'
  // Removing its provider was the user's choice, not a fault: the composer says why it cannot continue (GEN-352).
  const unavailable = session.continuationUnavailableReason
  if (unavailable && !providerRemovedReasons.includes(unavailable)) return 'error'
  return status === 'completed' ? 'done' : 'idle'
}

export function sessionRow(
  session: SessionSummary,
  backgroundActivity?: BackgroundActivity
): Omit<SessionRowView, 'project' | 'timeLabel'> & { lastActivityAtMs: number; hasBackgroundTask: boolean } {
  const state = sessionState(session, backgroundActivity)
  return {
    title: session.title,
    unread: session.unread,
    state,
    lastActivityAtMs: session.lastActivityAtMs,
    preview: latestReply(session),
    hasBackgroundTask: !!backgroundActivity?.hasCommand,
    childCount: 0,
    provider: providerMark(session.provider)
  }
}

/** A waiting command is shown as written: its stars and underscores are not Markdown. */
function latestReply(session: SessionSummary) {
  const line = session.latestTurnPreview
  if (!line || session.pendingRequests > session.pendingQuestions) return line ?? undefined
  return plainReply(line) || undefined
}

export function projectViews(projects: Project[]): ProjectView[] {
  return projects.map((project) => ({ id: project.id, name: project.name, root: project.root }))
}

/** The default order: creation time, never the activity that updates the row. */
export function orderedSessions(sessions: SessionSummary[]) {
  return [...sessions].sort((a, b) => b.createdAtMs - a.createdAtMs || a.id.localeCompare(b.id))
}

/** A running Turn counts from its start, so a row moves when a Turn starts or ends and not on every event. */
function settledActivity(session: SessionSummary) {
  const running = session.latestTurnStatus === 'working' || session.latestTurnStatus === 'stopping'
  return (running ? session.latestTurnStartedAtMs : undefined) ?? session.lastActivityAtMs
}
const byName = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** One Project's Sessions in the order chosen for it. Equal ones keep the default order. */
export function sortedProjectSessions(sessions: SessionSummary[], sort: ProjectSort = 'created') {
  const ordered = orderedSessions(sessions)
  if (sort === 'activity') return ordered.sort((a, b) => settledActivity(b) - settledActivity(a))
  if (sort === 'name') return ordered.sort((a, b) => byName.compare(a.title, b.title))
  return ordered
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

export { listedSessions } from '@/app/listed-sessions'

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

/**
 * A group in Projects view lists its newest Sessions, then reveals the rest a page at a time
 * (GEN-290; T3 Code's settled shelf pages by 25).
 */
export const sessionShelf = { initial: 5, page: 25 } as const

/** States the limit never hides: the Session needs the user or is at work, background tasks included. */
const waitingStates = new Set<SessionState>([
  'needs-approval',
  'needs-answer',
  'working',
  'paused',
  'limited',
  'error',
  'background'
])

/** A Session a group lists past its limit: one that needs the user, is at work, or failed unseen. */
export function keepsListed(session: SessionSummary, backgroundActivity?: BackgroundActivity) {
  const state = sessionState(session, backgroundActivity)
  return (
    Boolean(backgroundActivity?.hasAgent || backgroundActivity?.hasCommand) ||
    waitingStates.has(state) ||
    (state === 'failed' && session.unread)
  )
}

/**
 * The Sessions a group lists, in its order: the first `shown`, then any later one `keep` holds
 * (the selected Session, one being renamed, one waiting). Show more reveals the next `more` hidden
 * Sessions by showing the first `nextShown`; `canShowLess` says whether folding back to the first
 * Sessions would hide any.
 */
export function shelvedSessions(sessions: SessionSummary[], shown: number, keep: (session: SessionSummary) => boolean) {
  const listedWithin = (limit: number) => sessions.filter((session, index) => index < limit || keep(session))
  const listed = listedWithin(shown)
  let more = 0
  let nextShown = shown
  while (nextShown < sessions.length && more < sessionShelf.page) {
    if (!keep(sessions[nextShown]!)) more += 1
    nextShown += 1
  }
  return {
    listed,
    more,
    nextShown,
    canShowLess: shown > sessionShelf.initial && listedWithin(sessionShelf.initial).length < listed.length
  }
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
  sidebar: { backgroundTaskSessions?: BackgroundSessions; readAtMs?: Readonly<Record<string, number>> } = {},
  /** The other computer these Sessions run on. */
  computer?: SessionComputer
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
    const { state, unread, lastActivityAtMs, hasBackgroundTask } = sessionRow(
      session,
      sidebar.backgroundTaskSessions?.get(id)
    )
    return {
      id,
      title: session.title,
      provider: providerMark(session.provider),
      computer,
      activity: { state, unread, lastActivityAtMs, hasBackgroundTask, readAtMs: sidebar.readAtMs?.[id] }
    }
  })
  return { tabs, rows }
}
