import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createRealWorkControlSource } from '../../apps/desktop/src/real-source/work-control-source.ts'

const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
const queue = {
  entries: [
    {
      id: 'q1',
      text: 'Later',
      modelSelection: { ...selection, effort: 'low' },
      runtimeMode: 'workspace-write/on-request · opaque'
    }
  ],
  paused: true,
  pauseReason: 'Stopped by user'
}
const snapshot = () => ({
  providerChecks: [
    {
      providerInstance: 'codex',
      provider: 'Codex',
      checking: false,
      error: null,
      capabilities: { steering: true },
      availability: { models: [{ id: 'model-a', efforts: ['low', 'high'] }] },
      lastSuccessfulCatalog: { models: [{ id: 'model-a', efforts: ['low', 'high'] }] }
    }
  ],
  sessions: [
    { id: 's1', provider: 'Codex', providerInstance: 'codex', latestModelSelection: selection, queue },
    {
      id: 's2',
      provider: 'Codex',
      providerInstance: 'codex',
      latestModelSelection: { ...selection, effort: 'low' },
      queue: { entries: [], paused: true, pauseReason: null }
    }
  ]
})
const receipt = (command, accepted = true) => ({
  commandId: command.commandId,
  sessionId: command.sessionId,
  projectId: null,
  turnId: null,
  accepted,
  error: accepted ? null : 'Already dispatched'
})

test('engine snapshots own queued settings and pause while receipts do not mutate them', async () => {
  const commands = []
  const source = createRealWorkControlSource(async (command) => {
    commands.push(command)
    return receipt(command, command.kind !== 'removeQueuedMessage')
  })
  let updates = 0
  const unsubscribe = source.subscribe(() => updates++)
  source.update(snapshot())
  const first = source.read().sessions.s1
  assert.deepEqual(first.next, { selection })
  assert.deepEqual(first.queue, [
    {
      id: 'q1',
      text: 'Later',
      options: { selection: { ...selection, effort: 'low' }, runtimeMode: queue.entries[0].runtimeMode }
    }
  ])
  assert.equal(first.paused, true)
  assert.equal(first.pausedReason, 'Stopped by user')
  assert.equal(source.read().sessions.s2.paused, true)
  assert.equal(source.read().sessions.s2.pausedReason, undefined)
  assert.equal(first.canSteer, false)
  assert.equal(source.canConfigureSelection, false)
  assert.equal(source.steer, undefined)
  assert.equal(source.steerQueued, undefined)

  assert.equal((await source.enqueue('s2', 'Next', 'c1')).accepted, true)
  assert.equal((await source.remove('s1', 'q1', 'c2')).accepted, false)
  assert.equal((await source.resume('s1', 'c3')).accepted, true)
  assert.deepEqual(commands, [
    {
      kind: 'queueMessage',
      commandId: 'c1',
      sessionId: 's2',
      text: 'Next',
      modelSelection: { ...selection, effort: 'low' }
    },
    { kind: 'removeQueuedMessage', commandId: 'c2', sessionId: 's1', messageId: 'q1' },
    { kind: 'resumeQueue', commandId: 'c3', sessionId: 's1' }
  ])
  assert.deepEqual(source.read().sessions.s1, first)
  assert.deepEqual(source.read().sessions.s2.queue, [])

  const next = snapshot()
  next.sessions = [{ ...next.sessions[0], queue: { entries: [], paused: false, pauseReason: null } }]
  source.update(next)
  assert.deepEqual(source.read().sessions.s1.queue, [])
  assert.equal(source.read().sessions.s1.paused, false)
  assert.equal(source.read().sessions.s2, undefined)
  assert.equal(updates, 2)
  unsubscribe()
  source.update({ ...next, sessions: [] })
  assert.equal(updates, 2)
})

test('enqueue requires the bound provider and a current catalog with the actual selection', async () => {
  const commands = []
  const source = createRealWorkControlSource(async (command) => {
    commands.push(command)
    return receipt(command)
  })
  const data = snapshot()
  data.providerChecks[0].checking = true
  source.update(data)
  assert.match((await source.enqueue('s1', 'Next', 'checking')).error, /catalog/i)
  data.providerChecks[0].checking = false
  data.providerChecks[0].availability = null
  source.update(data)
  assert.match((await source.enqueue('s1', 'Next', 'stale')).error, /catalog/i)
  data.providerChecks[0].availability = { models: [{ id: 'model-a', efforts: ['low'] }] }
  source.update(data)
  assert.match((await source.enqueue('s1', 'Next', 'effort')).error, /effort/i)
  data.providerChecks[0].availability.models[0].efforts = ['high']
  data.providerChecks[0].provider = 'Other'
  source.update(data)
  assert.match((await source.enqueue('s1', 'Next', 'provider')).error, /catalog/i)
  data.providerChecks[0].provider = 'Codex'
  data.sessions[0] = { ...data.sessions[0], latestModelSelection: { ...selection, provider: 'Other' } }
  source.update(data)
  assert.match((await source.enqueue('s1', 'Next', 'selection')).error, /provider/i)
  assert.match((await source.enqueue('missing', 'Next', 'missing')).error, /not found/i)
  assert.deepEqual(commands, [])
})

test('close fences later snapshots, notifications, subscriptions and queue dispatch', async () => {
  const commands = []
  const source = createRealWorkControlSource(async (command) => {
    commands.push(command)
    return receipt(command)
  })
  let updates = 0
  source.subscribe(() => updates++)
  source.update(snapshot())
  const before = source.read()
  source.close()
  source.subscribe(() => updates++)
  source.update({ ...snapshot(), sessions: [] })
  source.publish()
  assert.equal(source.read(), before)
  assert.equal(updates, 1)
  assert.match((await source.enqueue('s1', 'Next', 'enqueue')).error, /closed/i)
  assert.match((await source.remove('s1', 'q1', 'remove')).error, /closed/i)
  assert.match((await source.resume('s1', 'resume')).error, /closed/i)
  assert.deepEqual(commands, [])
})

test('mode commands capture the draft identity and receipts never replace a newer provider draft', async () => {
  const commands = []
  let finish
  const source = createRealWorkControlSource((command) => {
    commands.push(command)
    return new Promise((resolve) => {
      finish = resolve
    })
  })
  const data = snapshot()
  const catalog = {
    defaultModes: { runtimeMode: 'workspace-write', interactionMode: 'default' },
    runtimeModes: [
      { id: 'workspace-write', label: 'Accept edits', description: '', warning: false },
      { id: 'full-access', label: 'Full access', description: '', warning: true }
    ],
    supportsPlan: true,
    planRuntimeLabel: null
  }
  data.providerChecks[0].workModeCatalog = catalog
  data.setup = { providerInstance: 'codex', workModeRevision: 'draft-one', workModes: catalog.defaultModes }
  source.update(data)
  const pending = source.configureDraft({ runtimeMode: 'full-access' }, 'mode-one')
  assert.equal(source.read().configuring, true)
  assert.deepEqual(source.read().draft, catalog.defaultModes)
  assert.deepEqual(commands[0], {
    kind: 'configureWorkModes',
    commandId: 'mode-one',
    sessionId: null,
    expectedProviderInstance: 'codex',
    expectedDraftRevision: 'draft-one',
    modes: { runtimeMode: 'full-access', interactionMode: 'default' }
  })
  assert.equal((await source.configureDraft({ interactionMode: 'plan' }, 'mode-two')).accepted, false)
  const changed = snapshot()
  changed.providerChecks[0] = { ...data.providerChecks[0], providerInstance: 'other' }
  changed.setup = { providerInstance: 'other', workModeRevision: 'draft-two', workModes: catalog.defaultModes }
  source.update(changed)
  finish(receipt(commands[0], false))
  assert.equal((await pending).accepted, false)
  assert.deepEqual(source.read().draft, catalog.defaultModes)
  assert.equal(source.read().configuring, false)
  assert.equal(commands.length, 1)
})
