import assert from 'node:assert/strict'
import { test } from 'node:test'
import { isConfiguring } from '../../apps/desktop/src/app-source/work-control-source.ts'
import { createRealWorkControlSource } from '../../apps/desktop/src/real-source/work-control-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { CommandReceipt, MessageQueue, ModelSelection, Snapshot, SteerReceipt, WorkModeCatalog } from '../../apps/desktop/src/generated/contracts.ts' */

/** The receipt of a command the source refused locally, which dispatched nothing. */
const refusal = (
  /** @type {import('../../apps/desktop/src/app-source/work-control-source.ts').BuiltCommand} */ built
) => ('refused' in built ? built.refused : undefined)

/** @type {ModelSelection} */
const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
/** @type {MessageQueue} */
const queue = {
  entries: [
    {
      id: 'q1',
      text: 'Later',
      modelSelection: { ...selection, effort: 'low' },
      runtimeMode: 'workspace-write/on-request · opaque',
      workModes: null
    }
  ],
  paused: true,
  pauseReason: 'Stopped by user'
}
/** @type {() => Snapshot} */
const snapshot = () =>
  partialWire({
    providerChecks: [
      {
        providerInstance: 'codex',
        catalogRevision: 'catalog-a',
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
/** @type {(command: { commandId: string; sessionId?: string }, accepted?: boolean) => CommandReceipt} */
const receipt = (command, accepted = true) => ({
  commandId: command.commandId,
  sessionId: command.sessionId,
  projectId: null,
  turnId: null,
  accepted,
  error: accepted ? null : 'Already dispatched'
})

test('a delegated Session omits Ask without changing its parent menu', () => {
  const data = snapshot()
  data.providerChecks[0].workModeCatalog = partialWire({
    defaultModes: { runtimeMode: 'manual', interactionMode: 'default' },
    runtimeModes: [
      { id: 'manual', level: 'approval-required' },
      { id: 'read-only', level: 'read-only' },
      { id: 'auto', level: 'auto' }
    ]
  })
  data.sessions[1].delegatedBy = { parentSessionId: 's1', taskId: 'task' }
  data.sessions[1].nextWorkModes = { runtimeMode: 'read-only', interactionMode: 'default' }
  const source = createRealWorkControlSource(async () => {
    throw new Error('Unexpected command')
  })
  source.update(data)
  const { s1, s2 } = source.read().sessions
  assert.deepEqual(
    s1.catalog?.runtimeModes.map((mode) => mode.id),
    ['manual', 'read-only', 'auto']
  )
  assert.deepEqual(
    s2.catalog?.runtimeModes.map((mode) => mode.id),
    ['read-only', 'auto']
  )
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
  assert.equal(source.canConfigureSelection, true)

  const queued = source.queueCommand('s2', 'Next', 'c1')
  assert.ok('command' in queued)
  commands.push(queued.command)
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
  assert.match(refusal(source.queueCommand('s1', 'Next', 'checking'))?.error, /catalog/i)
  data.providerChecks[0].checking = false
  data.providerChecks[0].availability = null
  source.update(data)
  assert.match(refusal(source.queueCommand('s1', 'Next', 'stale'))?.error, /catalog/i)
  data.providerChecks[0].availability = partialWire({ models: [{ id: 'model-a', efforts: ['low'] }] })
  source.update(data)
  assert.match(refusal(source.queueCommand('s1', 'Next', 'effort'))?.error, /effort/i)
  data.providerChecks[0].availability.models[0].efforts = ['high']
  data.providerChecks[0].provider = 'Other'
  source.update(data)
  assert.match(refusal(source.queueCommand('s1', 'Next', 'provider'))?.error, /catalog/i)
  data.providerChecks[0].provider = 'Codex'
  data.sessions[0] = { ...data.sessions[0], latestModelSelection: { ...selection, provider: 'Other' } }
  source.update(data)
  assert.match(refusal(source.queueCommand('s1', 'Next', 'selection'))?.error, /provider/i)
  assert.match(refusal(source.queueCommand('missing', 'Next', 'missing'))?.error, /not found/i)
  assert.deepEqual(commands, [])
})

test('saved selection uses the bound catalog revision and queue admission uses published next settings', async () => {
  const commands = []
  const catalogRevision = 'catalog-b'
  let rejectModes = false
  const source = createRealWorkControlSource(async (command) => {
    commands.push(command)
    if (command.kind === 'configureSessionModel' && command.expectedCatalogRevision !== catalogRevision)
      return { ...receipt(command, false), error: 'The provider model catalog changed; choose the model again' }
    if (command.kind === 'configureWorkModes' && rejectModes)
      return { ...receipt(command, false), error: 'Work mode is no longer available.' }
    return receipt(command)
  })
  const data = snapshot()
  const modelSelection = { ...selection, model: 'model-b', effort: null }
  data.providerChecks[0].availability.models.push(partialWire({ id: modelSelection.model, efforts: ['low'] }))
  data.providerChecks[0].workModeCatalog = partialWire({
    defaultModes: { runtimeMode: 'auto', interactionMode: 'default' }
  })
  source.update(data)
  const patch = { selection: modelSelection, runtimeMode: 'read-only' }
  const stale = await source.configure('s1', patch, 'stale')
  assert.equal(stale.accepted, false)
  assert.match(stale.error, /catalog changed/)
  assert.equal(commands.length, 1, 'a rejected selection does not send the mode command')
  assert.equal(isConfiguring(source.read(), 's1'), false)
  assert.deepEqual(source.read().sessions.s1.next.selection, selection)

  data.providerChecks[0].catalogRevision = catalogRevision
  source.update(data)
  assert.equal((await source.configure('s1', patch, 'update')).accepted, true)
  assert.deepEqual(commands.slice(1), [
    {
      kind: 'configureSessionModel',
      commandId: 'update:model',
      sessionId: 's1',
      expectedProviderInstance: 'codex',
      expectedCatalogRevision: 'catalog-b',
      modelSelection
    },
    {
      kind: 'configureWorkModes',
      commandId: 'update',
      sessionId: 's1',
      expectedProviderInstance: 'codex',
      expectedDraftRevision: null,
      modes: { runtimeMode: 'read-only', interactionMode: 'default' }
    }
  ])
  assert.deepEqual(source.read().sessions.s1.next.selection, selection, 'a receipt does not replace engine state')
  const nextSelection = { ...modelSelection, effort: 'low' }
  data.sessions[0].nextModelSelection = nextSelection
  source.update(data)
  assert.deepEqual(source.read().sessions.s1.next.selection, nextSelection)
  const later = source.queueCommand('s1', 'Later with the next model', 'queue')
  assert.ok('command' in later)
  assert.deepEqual(later.command.kind === 'queueMessage' && later.command.modelSelection, nextSelection)
  assert.deepEqual(source.read().sessions.s1.queue[0].options.selection, queue.entries[0].modelSelection)

  rejectModes = true
  const partial = await source.configure('s1', patch, 'partial')
  assert.equal(partial.commandId, 'partial')
  assert.equal(partial.accepted, false)
  assert.match(partial.error, /The next model was saved. Work mode is no longer available/)
  assert.deepEqual(
    commands.slice(-2).map((command) => command.commandId),
    ['partial:model', 'partial']
  )
})

test('steering is fenced to the offered Turn and admission never removes a queued message', async () => {
  const commands = []
  const source = createRealWorkControlSource(async (command) => {
    commands.push(command)
    return { ...receipt(command), turnId: /** @type {{ expectedTurnId?: string }} */ (command).expectedTurnId }
  })
  const data = snapshot()
  data.sessions[0].latestTurnStatus = 'working'
  data.sessions[0].steerableTurnId = 't1'
  source.update(data)
  assert.equal(source.read().sessions.s1.canSteer, true)
  const guide = source.steerCommand('s1', 'Follow the active plan', 'guide', 't1')
  assert.ok('command' in guide)
  commands.push(guide.command)
  assert.equal((await source.steerQueued('s1', 'q1', 'promote', 't1')).accepted, true)
  assert.deepEqual(commands, [
    {
      kind: 'steerTurn',
      commandId: 'guide',
      sessionId: 's1',
      expectedTurnId: 't1',
      expectedProviderInstance: 'codex',
      text: 'Follow the active plan'
    },
    {
      kind: 'steerQueuedMessage',
      commandId: 'promote',
      sessionId: 's1',
      expectedTurnId: 't1',
      expectedProviderInstance: 'codex',
      messageId: 'q1'
    }
  ])
  assert.equal(source.read().sessions.s1.queue.length, 1)
  /** @type {SteerReceipt} */
  const outcome = partialWire({ turnId: 't1', text: 'Later', status: 'submitting', reason: null })
  data.sessions[0].latestSteer = outcome
  source.update(data)
  assert.equal(source.read().sessions.s1.steer.status, 'submitting')
  assert.equal((await source.steerQueued('s1', 'q1', 'duplicate', 't1')).accepted, false)
  data.sessions[0].latestSteer = { ...outcome, status: 'uncertain', reason: 'Delivery unconfirmed.' }
  data.sessions[0].latestTurnStatus = 'stopping'
  source.update(data)
  assert.equal(source.read().sessions.s1.steer.reason, 'Delivery unconfirmed.')
  assert.equal(refusal(source.steerCommand('s1', 'Stop race', 'stopping', 't1'))?.accepted, false)
  data.sessions[0].steerableTurnId = 't2'
  data.sessions[0].latestTurnStatus = 'working'
  source.update(data)
  assert.equal(refusal(source.steerCommand('s1', 'Different Turn', 'stale', 't1'))?.accepted, false)
  data.providerChecks[0].capabilities = partialWire({ steering: false })
  source.update(data)
  assert.equal(refusal(source.steerCommand('s1', 'Unsupported', 'unsupported', 't2'))?.accepted, false)
  assert.equal(commands.length, 2, 'no stale, stopping or unsupported steer reached the engine')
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
  assert.match(refusal(source.queueCommand('s1', 'Next', 'enqueue'))?.error, /closed/i)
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
  /** @type {WorkModeCatalog} */
  const catalog = {
    defaultModes: { runtimeMode: 'auto', interactionMode: 'default' },
    runtimeModes: [
      { id: 'auto', label: 'Auto', description: '', warning: false, level: 'auto' },
      { id: 'full-access', label: 'Full access', description: '', warning: true, level: 'full-access' }
    ],
    supportsPlan: true,
    planRuntimeLabel: null
  }
  data.providerChecks[0].workModeCatalog = catalog
  data.draft = partialWire({
    providerInstance: 'codex',
    workModeRevision: 'draft-one',
    workModes: catalog.defaultModes
  })
  source.update(data)
  const pending = source.configureDraft({ runtimeMode: 'full-access' }, 'mode-one')
  assert.equal(isConfiguring(source.read(), null), true)
  assert.equal(isConfiguring(source.read(), 's1'), false, 'a draft change does not lock a Session')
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
  changed.draft = partialWire({
    providerInstance: 'other',
    workModeRevision: 'draft-two',
    workModes: catalog.defaultModes
  })
  source.update(changed)
  finish(receipt(commands[0], false))
  assert.equal((await pending).accepted, false)
  assert.deepEqual(source.read().draft, catalog.defaultModes)
  assert.equal(isConfiguring(source.read(), null), false)
  assert.equal(commands.length, 1)
})

test('a work settings change locks only the Session it started in', async () => {
  const commands = []
  /** @type {Map<string, (receipt: CommandReceipt) => void>} */
  const pending = new Map()
  const source = createRealWorkControlSource((command) => {
    commands.push(command)
    return new Promise((resolve) => pending.set(command.commandId, resolve))
  })
  const data = snapshot()
  data.providerChecks[0].workModeCatalog = partialWire({
    defaultModes: { runtimeMode: 'auto', interactionMode: 'default' }
  })
  source.update(data)

  const first = source.configure('s1', { interactionMode: 'plan' }, 'a')
  assert.equal(isConfiguring(source.read(), 's1'), true)
  assert.equal(isConfiguring(source.read(), 's2'), false)
  assert.equal(isConfiguring(source.read(), null), false)
  const again = await source.configure('s1', { runtimeMode: 'read-only' }, 'a-again')
  assert.equal(again.accepted, false)
  assert.equal(again.error, 'Wait for the work settings change to finish.')

  const second = source.configure('s2', { interactionMode: 'plan' }, 'b')
  assert.deepEqual(
    commands.map((command) => [command.commandId, command.sessionId]),
    [
      ['a', 's1'],
      ['b', 's2']
    ],
    'a change for another Session reaches the engine while the first is in flight'
  )
  pending.get('b')(receipt(commands[1]))
  assert.equal((await second).accepted, true)
  assert.equal(isConfiguring(source.read(), 's1'), true, 'the first Session stays locked')
  assert.equal(isConfiguring(source.read(), 's2'), false)
  source.update(data)
  assert.equal(isConfiguring(source.read(), 's1'), true, 'a snapshot keeps the in-flight change')
  pending.get('a')(receipt(commands[0]))
  assert.equal((await first).accepted, true)
  assert.equal(isConfiguring(source.read(), 's1'), false)
})
