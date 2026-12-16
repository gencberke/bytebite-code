import type { ArchivedSessionsState } from '@/app-source/session-archive-source'
import type { ArchivedSessionsView } from '@/components/settings/session-archive-view'
import { archivedAtLabel, sessionArchiveLabels } from '../components/settings/session-archive-wording.ts'

/** The archived list as Settings shows it; a closed list reads as loading until its first page. */
export function archivedSessionsView(state: ArchivedSessionsState, nowMs: number): ArchivedSessionsView {
  if (state.status === 'closed' || state.status === 'loading') return { status: 'loading' }
  if (state.status === 'error') return { status: 'error', error: state.error ?? sessionArchiveLabels.readFailed }
  return {
    status: 'ready',
    rows: state.sessions.map((session) => ({
      id: session.sessionId,
      threadId: session.providerConversationReference ?? undefined,
      title: session.title,
      projectName: session.projectName ?? undefined,
      archivedLabel: archivedAtLabel(session.archivedAtMs, nowMs),
      restoring: state.restoring.has(session.sessionId),
      restoreError: state.restoreErrors[session.sessionId]
    })),
    hasMore: state.hasMore,
    loadingMore: state.loadingMore,
    error: state.error
  }
}
