import type { BackgroundSessions } from '@/app-source/background-tasks-source'
import type { SessionSummary, WorkspaceCheckout } from '@/generated/contracts'
import type { ActivityGrouping } from '@/lib/activity-grouping'
import type { ActivityFilters } from '@/lib/activity-filters'
import { activityKey } from '@/app/activity-preferences'
import { markExpiresAt } from '@/components/session-list/session-activity-time'
import { activitySections } from './activity-sections'

export type ActivityPart = {
  id?: string
  sessions: SessionSummary[]
  backgroundTaskSessions?: BackgroundSessions
  readAtMs?: Readonly<Record<string, number>>
  checkouts?: ReadonlyMap<string, WorkspaceCheckout>
}

export function projectKey(computer: string | undefined, project: string | null) {
  return project ? activityKey(computer, project) : 'none'
}

// The first and last dates are inclusive in the viewer's local time, even across DST.
function dateBounds(period: string | undefined, today: number) {
  if (!period) return
  if (period === 'today' || period === 'week' || period === 'month') {
    const start = new Date(today)
    start.setDate(start.getDate() - (period === 'week' ? 6 : period === 'month' ? 29 : 0))
    return [start.getTime(), Infinity] as const
  }
  const [first, last] = period.split('/')
  const end = new Date(last + 'T00:00')
  end.setDate(end.getDate() + 1)
  return [new Date(first + 'T00:00').getTime(), end.getTime()] as const
}

/** The sidebar and its keyboard shortcuts use the same projection. IDs are local to each computer. */
export function activityList<T extends ActivityPart>(
  own: T,
  others: T[] | undefined,
  grouping: ActivityGrouping,
  filters: ActivityFilters,
  today: number,
  now: number,
  /** Stays listed whatever it now matches (`keptSession`). */
  kept?: string
) {
  const owners = new Map<SessionSummary, T>()
  for (const part of others ?? []) for (const session of part.sessions) owners.set(session, part)
  const owner = (session: SessionSummary) => owners.get(session) ?? own
  const bounds = dateBounds(filters.date?.[0], today)
  let hidden = 0
  let filterExpiry: number | undefined
  const sections = activitySections(
    others ? [...own.sessions, ...others.flatMap((part) => part.sessions)] : own.sessions,
    grouping,
    (session) => owner(session).backgroundTaskSessions?.get(session.id),
    today,
    now,
    (session) => owner(session).readAtMs?.[session.id],
    Object.keys(filters).length
      ? (session, state, attention) => {
          const part = owner(session)
          // The Done and Failed marks turn into Idle after the read grace period.
          // Even an excluded Session can become visible at that instant.
          if (filters.status && !session.unread && (state === 'done' || state === 'failed')) {
            const expiry = markExpiresAt(session.lastActivityAtMs, part.readAtMs?.[session.id])
            if (expiry <= now) state = 'idle'
            else filterExpiry = Math.min(filterExpiry ?? expiry, expiry)
          }
          const matches =
            (!filters.environment || filters.environment.includes(part.id || 'local')) &&
            (!filters.project || filters.project.includes(projectKey(part.id, session.projectId))) &&
            (!filters.provider || filters.provider.includes(session.provider)) &&
            (!filters.status ||
              filters.status.includes(state === 'background' ? 'working' : state) ||
              (attention && filters.status.includes('attention'))) &&
            (!filters.read || filters.read.includes(session.unread ? 'unread' : 'read')) &&
            (!filters.worktree ||
              filters.worktree.includes(
                (part.checkouts?.get(session.workspace)?.isWorktree ?? !!session.worktree) ? 'linked' : 'plain'
              )) &&
            (!bounds || (session.lastActivityAtMs >= bounds[0] && session.lastActivityAtMs < bounds[1]))
          const visible = matches || (kept !== undefined && activityKey(part.id, session.id) === kept)
          if (!visible && attention) hidden++
          return visible
        }
      : undefined
  )
  const nextExpiry = filterExpiry ?? sections.find((section) => section.id === 'done')?.nextExpiry
  return { sections, owners, hidden, nextExpiry }
}
