import type { Session } from '@/generated/contracts'
import type { SessionRowView } from '@/components/session-list/session-list-view'

export function sessionRow(session: Session): Omit<SessionRowView, 'project'> {
  const turn = session.turns[0]!
  const pending = session.requests.some((request) => request.status === 'pending')
  const state = pending
    ? 'needs-approval'
    : turn.status === 'working' || turn.status === 'stopping'
      ? 'working'
      : turn.status === 'completed'
        ? 'done'
        : turn.status === 'failed'
          ? 'failed'
          : 'idle'
  return {
    title: session.title,
    unread: false,
    state,
    timeLabel: '',
    childCount: 0,
    model: turn.modelSelection.model,
    provider: { name: session.provider, mark: session.provider === 'Codex' ? 'codex' : undefined }
  }
}
