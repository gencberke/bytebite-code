import assert from 'node:assert/strict'
import test from 'node:test'
import type { QueuedWork, SessionWorkControl } from '../src/app-source/work-control-source'
import { workControlView } from '../src/screens/work-control-mapping'

// The owner asked that background tasks never appear above the composer (2026-11-24, again on
// 2026-11-27): a Codex task that ended after its Turn queues a provider follow-up, and the tray
// listed it as "Background task ended: …" with a model, effort and Delete.

const selection = { provider: 'codex', model: 'gpt', effort: 'high' }
const entry = (id: string, text: string, backgroundTaskId?: string): QueuedWork => ({
  id,
  text,
  ...(backgroundTaskId ? { backgroundTaskId } : {}),
  options: { selection, runtimeMode: 'full-access' }
})
const control = (queue: QueuedWork[], paused = false): SessionWorkControl => ({
  next: { selection },
  queue,
  appliedGuidance: [],
  paused,
  canSteer: true
})
const working = { id: 'turn', status: 'working' } as const

test('a queued background-task follow-up is not listed on the composer while the queue flows', () => {
  const view = workControlView(
    control([entry('task', 'Background task ended: pnpm check', 'job'), entry('user', 'Then update the docs')]),
    working,
    (id) => id
  )
  assert.deepEqual(
    view.messages.map((message) => message.text),
    ['Then update the docs']
  )
})

test('a paused queue lists its background-task follow-up so the user can resume or delete it', () => {
  const view = workControlView(
    control([entry('task', 'Background task ended: pnpm check', 'job')], true),
    undefined,
    (id) => id
  )
  assert.deepEqual(
    view.messages.map((message) => [message.text, message.canSteer]),
    [['Background task ended: pnpm check', false]]
  )
})

test('a queued row reads its effort as the composer does', () => {
  const view = workControlView(
    control([
      {
        ...entry('user', 'Then update the docs'),
        options: { selection: { ...selection, effort: 'xhigh' }, runtimeMode: 'full-access' }
      }
    ]),
    working,
    (id) => id
  )
  assert.equal(view.messages[0]?.settingsLabel, 'gpt · Extra high · Full access')
})

test('Delete and Edit wait while a queued message is being steered, and say why', () => {
  const view = workControlView(
    {
      ...control([entry('steering', 'Steer this'), entry('other', 'Keep this')]),
      steer: { turnId: 'turn', queueMessageId: 'steering', text: 'Steer this', status: 'submitting' }
    },
    working,
    (id) => id
  )
  assert.deepEqual(
    view.messages.map((message) => [message.id, message.deleteUnavailable, message.canEdit]),
    [
      ['steering', 'Wait for this message to finish steering.', false],
      ['other', undefined, undefined]
    ]
  )
})
