import type { SessionSummary } from '../generated/contracts'

/**
 * The Sessions the sidebar lists (D-77): a delegated child shows only inside its parent Session,
 * in its chat, Session details and side panel. A child whose parent is no longer an active
 * Session, deleted or archived, is listed like any other, since nothing else leads to it.
 */
export function listedSessions(sessions: SessionSummary[]) {
  const ids = new Set(sessions.map((session) => session.id))
  const listed = sessions.filter((session) => !session.delegatedBy || !ids.has(session.delegatedBy.parentSessionId))
  return listed.length === sessions.length ? sessions : listed
}
