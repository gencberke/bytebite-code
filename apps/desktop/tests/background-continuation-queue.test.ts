import assert from 'node:assert/strict'
import test from 'node:test'
import type { QueuedWork, SessionWorkControl } from '../src/app-source/work-control-source'
import type { Snapshot } from '../src/generated/contracts'
import { createRealWorkControlSource } from '../src/real-source/work-control-source'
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

test('while a queued message steers the Turn, its row waits and the others say another message is steering', () => {
  // The engine's own Session summary, through the real projection: the Turn is ready to steer and
  // the Steer of `steering` has not settled.
  const source = createRealWorkControlSource(async () => {
    throw new Error('No commands in this test')
  })
  source.update({
    sequence: 1,
    providerChecks: [{ providerInstance: 'codex', provider: 'Codex', capabilities: { steering: true } }],
    sessions: [
      {
        id: 's1',
        provider: 'Codex',
        providerInstance: 'codex',
        latestTurnStatus: 'working',
        steerableTurnId: 'turn',
        latestModelSelection: selection,
        nextWorkModes: null,
        queue: {
          entries: [
            {
              id: 'steering',
              text: 'Steer this',
              modelSelection: selection,
              runtimeMode: 'full-access',
              workModes: null
            },
            { id: 'other', text: 'Keep this', modelSelection: selection, runtimeMode: 'full-access', workModes: null }
          ],
          paused: false,
          pauseReason: null
        },
        latestSteer: {
          commandId: 'steer',
          turnId: 'turn',
          itemId: 'steer-item',
          queueMessageId: 'steering',
          text: 'Steer this',
          status: 'submitting',
          reason: null
        }
      }
    ]
  } as unknown as Snapshot)
  const view = workControlView(source.read().sessions.s1!, working, (id) => id, { followUp: 'steer' })
  assert.deepEqual(
    view.messages.map((message) => [
      message.id,
      message.steerUnavailable,
      message.deleteUnavailable,
      message.canEdit,
      message.note
    ]),
    [
      [
        'steering',
        'Wait for this message to finish steering.',
        'Wait for this message to finish steering.',
        false,
        undefined
      ],
      [
        'other',
        'Another message is still steering this turn.',
        undefined,
        undefined,
        'Sends after this turn. Another message is still steering this turn.'
      ]
    ]
  )
})

test('a Turn in Plan offers no Steer on queued rows and says why when Steer is the follow-up', () => {
  // Codex never opens steering on a Plan Turn (D-60), so a disabled "not ready yet" Steer would
  // wait forever. Plan reads like a provider that never steers.
  const plan = { ...working, workModes: { runtimeMode: 'full-access', interactionMode: 'plan' as const } }
  const view = workControlView(
    { ...control([entry('user', 'Queue this while Plan works')]), providerSteers: true },
    plan,
    (id) => id,
    { followUp: 'steer' }
  )
  assert.equal(view.canSteer, false)
  assert.deepEqual(
    view.messages.map((message) => [message.steerUnavailable, message.note]),
    [[undefined, "Sends after this turn. A turn in Plan can't be steered."]]
  )
})

test("a delegated child's Request notice is listed but offers neither Steer nor Edit", () => {
  // The engine's queued entry, through the real projection: the notice starts as its own Turn as
  // sent, so the row is the parent's ordinary queued line without the controls that would change it.
  const source = createRealWorkControlSource(async () => {
    throw new Error('No commands in this test')
  })
  source.update({
    sequence: 1,
    providerChecks: [{ providerInstance: 'codex', provider: 'Codex', capabilities: { steering: true } }],
    sessions: [
      {
        id: 's1',
        provider: 'Codex',
        providerInstance: 'codex',
        latestTurnStatus: 'working',
        steerableTurnId: 'turn',
        latestModelSelection: selection,
        nextWorkModes: null,
        queue: {
          entries: [
            {
              id: 'notice',
              text: 'Your delegated task Crate check asks: Which crate should I test?',
              senderSessionId: 'child',
              childRequestId: 'request',
              modelSelection: selection,
              runtimeMode: 'full-access',
              workModes: null
            },
            {
              id: 'user',
              text: 'Then update the docs',
              modelSelection: selection,
              runtimeMode: 'full-access',
              workModes: null
            }
          ],
          paused: false,
          pauseReason: null
        }
      }
    ]
  } as unknown as Snapshot)
  const view = workControlView(source.read().sessions.s1!, working, (id) => id, { followUp: 'steer' })
  assert.deepEqual(
    view.messages.map((message) => [message.id, message.canSteer, message.canEdit, message.note]),
    [
      ['notice', false, false, undefined],
      ['user', undefined, undefined, undefined]
    ]
  )
})

test('a runtime without steering offers only Queue even when the provider supports Steer', () => {
  const source = createRealWorkControlSource(async () => {
    throw new Error('No commands in this test')
  })
  const modelSelection = { provider: 'OpenCode', model: 'test', effort: null }
  source.update({
    sequence: 1,
    providerChecks: [{ providerInstance: 'opencode', provider: 'OpenCode', capabilities: { steering: true } }],
    sessions: [
      {
        id: 's1',
        provider: 'OpenCode',
        providerInstance: 'opencode',
        latestTurnStatus: 'working',
        steeringUnavailable: true,
        latestModelSelection: modelSelection,
        queue: {
          entries: [{ id: 'user', text: 'Next', modelSelection, runtimeMode: 'full-access' }],
          paused: false
        }
      }
    ]
  } as unknown as Snapshot)
  const view = workControlView(source.read().sessions.s1!, working, (id) => id, {
    followUp: 'steer',
    providerName: 'OpenCode'
  })
  assert.equal(view.canSteer, false)
  assert.equal(view.messages[0]?.steerUnavailable, undefined)
  assert.equal(view.messages[0]?.note, "Sends after this turn. OpenCode can't steer a turn in progress.")
})
