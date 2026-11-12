import type { SessionSummary } from '@/generated/contracts'
import type { SessionRowView } from '@/components/session-list/session-list-view'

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
    unread: false,
    state,
    timeLabel: '',
    childCount: 0,
    model: session.latestModelSelection.model,
    provider: { name: session.provider, mark: session.provider === 'Codex' ? 'codex' : undefined }
  }
}
