import assert from 'node:assert/strict'
import test from 'node:test'
import type { SessionSummary } from '../src/generated/contracts'
import { listedSessions } from '../src/screens/session-list-mapping'

/** D-77: a delegated child is listed only inside its parent, while that parent is an active Session. */

const summary = (id: string, patch: Partial<SessionSummary> = {}): SessionSummary => ({
  id,
  title: id,
  workspace: '/workspace',
  projectId: null,
  pinned: false,
  unread: false,
  provider: 'Codex',
  providerInstance: 'default',
  providerConversationReference: null,
  createdAtMs: 1,
  lastActivityAtMs: 1,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: { provider: 'Codex', model: 'model-a', effort: null },
  nextWorkModes: null,
  pendingRequests: 0,
  pendingQuestions: 0,
  queue: { entries: [], paused: false, pauseReason: null },
  ...patch
})

test('a delegated child is listed only once its parent is no longer an active Session', () => {
  const parent = summary('parent')
  const child = summary('child', { delegatedBy: { parentSessionId: 'parent', taskId: 'task-1' } })
  // Deleted or archived: either way the parent is gone from the active list.
  const orphan = summary('orphan', { delegatedBy: { parentSessionId: 'gone', taskId: 'task-2' } })
  assert.deepEqual(
    listedSessions([parent, child, orphan]).map((session) => session.id),
    ['parent', 'orphan']
  )
  const all = [parent, summary('other')]
  assert.equal(listedSessions(all), all, 'a list without children is kept as it is')
})
