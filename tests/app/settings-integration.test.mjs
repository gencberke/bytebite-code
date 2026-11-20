import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const submit = (world, kind, fields = {}) => world.submit({ kind, commandId: world.id(), ...fields })

async function start(world, text) {
  const receipt = await submit(world, 'startSession', { text })
  assert.equal(receipt.accepted, true, receipt.error)
  return receipt.sessionId
}

test('setting saves and log reads notify their own subscribers without publishing the session controller', async () => {
  const world = new MockWorld(70, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), {
    chooseWorkspace: async () => null,
    quit: async () => {}
  })
  const { settings, diagnostics } = world
  const settingsStatuses = []
  const logStatuses = []
  let sessionUpdates = 0
  const stopSettings = settings.subscribe(() => settingsStatuses.push(settings.read().status))
  const stopLog = diagnostics.subscribe(() => logStatuses.push(diagnostics.read().status))
  try {
    await setImmediate()
    const stopSession = controller.subscribe(() => sessionUpdates++)
    try {
      settings.setProfile('save-failure')
      settings.update({ detail: { reasoning: 'hidden' } })
      world.clock.advance(300)
      assert.equal(settings.read().draft.detail.reasoning, 'hidden')
      assert.equal(settings.read().committed.detail.reasoning, 'folded')
      settings.setProfile('ready')
      settings.retry()
      world.clock.advance(300)
      assert.equal(settings.read().committed.detail.reasoning, 'hidden')

      diagnostics.setProfile('unavailable')
      diagnostics.openLog()
      world.clock.advance(500)
      diagnostics.setProfile('ready')
      diagnostics.retryLog()
      diagnostics.closeLog()
      world.clock.advance(500)
      assert.equal(diagnostics.read().status, 'closed')

      assert.deepEqual(settingsStatuses, ['saving', 'error', 'saving', 'saved'])
      assert.deepEqual(logStatuses, ['loading', 'error', 'loading', 'closed'])
      assert.equal(sessionUpdates, 0)
    } finally {
      stopSession()
    }
  } finally {
    stopSettings()
    stopLog()
    controller.close()
    world.close()
  }
})

test('recovery uses only committed settings; failures and restart retain the last confirmed choice', () => {
  const world = new MockWorld(71, 'ready', 'm1')
  try {
    assert.equal(world.history.read().autoContinue, false)
    world.settings.update({ autoContinue: true })
    world.clock.advance(299)
    assert.equal(world.settings.read().status, 'saving')
    assert.equal(world.history.read().autoContinue, false)
    world.clock.advance(1)
    assert.equal(world.settings.read().status, 'saved')
    assert.equal(world.history.read().autoContinue, true)
    world.settings.setProfile('save-failure')
    world.settings.update({ autoContinue: false })
    world.clock.advance(300)
    assert.equal(world.settings.read().status, 'error')
    assert.equal(world.settings.read().draft.autoContinue, false)
    assert.equal(world.history.read().autoContinue, true)
    world.settings.setProfile('ready')
    world.settings.retry()
    world.clock.advance(300)
    assert.equal(world.history.read().autoContinue, false)
    world.settings.update({ autoContinue: true, keepRunning: true })
    world.clock.advance(200)
    world.simulateRestart()
    assert.equal(world.settings.read().draft.autoContinue, false)
    assert.equal(world.settings.read().draft.keepRunning, false)
    world.clock.advance(500)
    assert.equal(world.history.read().autoContinue, false)
    assert.equal(world.settings.read().committed.keepRunning, false)
  } finally {
    world.close()
  }
})

test('title generation captures the global model without changing the Session provider', async () => {
  const world = new MockWorld(72, 'ready', 'm1')
  try {
    const claudeTitle = { providerInstance: 'claude-default', model: 'claude-haiku-5-5', effort: 'high' }
    const codexTitle = { ...world.settings.read().committed.titleModel }
    world.settings.update({ titleModel: claudeTitle })
    world.clock.advance(300)
    assert.deepEqual(world.settings.read().committed.titleModel, claudeTitle)
    const id = await start(world, 'Check the global title model behavior')
    const session = world.sessions.get(id)
    assert.equal(session.provider, 'Codex')
    assert.equal(session.providerInstance, 'default')
    world.settings.update({ titleModel: codexTitle })
    world.clock.advance(300)
    world.providers.setProfile('claude-default', 'missing')
    world.clock.advance(900)
    assert.equal(world.workspaces.read().titles[id], 'fallback')
    assert.equal(session.title, 'Check the global title model behavior')
    assert.equal(session.providerInstance, 'default')
    assert.equal(session.turns[0].modelSelection.provider, 'Codex')
    world.settings.update({ titleModel: claudeTitle })
    world.clock.advance(300)
    assert.equal(world.settings.read().status, 'saved')
    assert.deepEqual(world.settings.read().committed.titleModel, claudeTitle)
    world.settings.update({ titleModel: { ...claudeTitle, effort: 'invalid' } })
    assert.equal(world.settings.read().status, 'error')
    assert.deepEqual(world.settings.read().committed.titleModel, claudeTitle)
  } finally {
    world.close()
  }
})

test('removed title provider keeps first-message fallback and manual rename wins a pending result', async () => {
  const world = new MockWorld(73, 'ready', 'm1')
  try {
    const claudeTitle = { providerInstance: 'claude-default', model: 'claude-haiku-5-5', effort: 'low' }
    world.settings.update({ titleModel: claudeTitle })
    world.clock.advance(300)
    await world.providers.remove('claude-default', world.id())
    const first = await start(world, 'Keep this first message as fallback')
    world.clock.advance(1200)
    assert.equal(world.sessions.get(first).providerInstance, 'default')
    assert.equal(world.sessions.get(first).title, 'Keep this first message as fallback')
    assert.equal(world.workspaces.read().titles[first], 'fallback')
    assert.deepEqual(world.settings.read().committed.titleModel, claudeTitle)
    world.settings.update({ titleModel: { providerInstance: 'default', model: 'gpt-6-luna', effort: 'medium' } })
    world.clock.advance(300)
    const second = await start(world, 'Pending generated title')
    await submit(world, 'renameSession', { sessionId: second, title: 'My chosen title' })
    world.clock.advance(1200)
    assert.equal(world.sessions.get(second).title, 'My chosen title')
    assert.equal(world.workspaces.read().titles[second], undefined)
  } finally {
    world.close()
  }
})

test('window close honors committed keep-running and otherwise stops work and pauses its queue', async () => {
  const world = new MockWorld(74, 'ready', 'm1')
  try {
    world.settings.update({ autoContinue: true, keepRunning: true })
    world.clock.advance(300)
    const id = await start(world, 'Work while the window is closed')
    assert.equal((await world.workControl.enqueue(id, 'Queued work', world.id())).accepted, true)
    world.simulateWindowClose()
    assert.equal(world.sessions.get(id).turns[0].status, 'working')
    assert.equal(world.workControl.read().sessions[id].queue.length, 1)
    assert.equal(world.workControl.read().sessions[id].pausedReason, undefined)
    world.settings.update({ keepRunning: false })
    world.clock.advance(300)
    world.simulateWindowClose()
    assert.equal(world.sessions.get(id).turns[0].status, 'stopping')
    assert.match(world.workControl.read().sessions[id].pausedReason, /stopped/i)
    world.clock.advance(500)
    assert.equal(world.sessions.get(id).turns[0].status, 'interrupted')
    assert.equal(world.history.read().sessions[id].recovery, undefined)
    world.clock.advance(10000)
    assert.equal(world.sessions.get(id).turns.length, 1)
    assert.equal(world.workControl.read().sessions[id].queue.length, 1)
  } finally {
    world.close()
  }
})

test('window close cancels an existing automatic recovery countdown when keep-running is off', async () => {
  const world = new MockWorld(75, 'ready', 'm1')
  try {
    world.settings.update({ autoContinue: true })
    world.clock.advance(300)
    const id = await start(world, 'Recover only after an unexpected restart')
    world.simulateRestart()
    assert.ok(world.history.read().sessions[id].recovery.autoContinueAt)
    world.simulateWindowClose()
    const recovery = world.history.read().sessions[id].recovery
    assert.equal(recovery.autoContinueAt, undefined)
    assert.equal(recovery.canContinue, true)
    world.clock.advance(10000)
    assert.equal(world.sessions.get(id).turns.length, 1)
    assert.equal(world.sessions.get(id).turns[0].status, 'interrupted')
  } finally {
    world.close()
  }
})

test('a pending save cannot restart recovery after window close; reopening permits new choices', async () => {
  const world = new MockWorld(77, 'ready', 'm1')
  try {
    const id = await start(world, 'Wait until I reopen the window')
    world.simulateRestart()
    assert.equal(world.history.read().sessions[id].recovery.autoContinueAt, undefined)
    world.settings.update({ autoContinue: true, keepRunning: true })
    world.simulateWindowClose()
    world.clock.advance(300)
    assert.equal(world.settings.read().committed.autoContinue, true)
    assert.equal(world.settings.read().committed.keepRunning, true)
    assert.equal(world.history.read().sessions[id].recovery.autoContinueAt, undefined)
    world.clock.advance(10000)
    assert.equal(world.sessions.get(id).turns.length, 1)
    world.simulateWindowOpen()
    world.settings.update({ autoContinue: false })
    world.clock.advance(300)
    world.settings.update({ autoContinue: true })
    world.clock.advance(300)
    assert.ok(world.history.read().sessions[id].recovery.autoContinueAt)
  } finally {
    world.close()
  }
})

test('simulated log failure retries and closing or restarting fences late results', () => {
  const world = new MockWorld(76, 'ready', 'm1')
  try {
    const log = world.diagnostics
    const path = log.read().path
    assert.match(path, /^\/mock\//)
    log.setProfile('unavailable')
    log.openLog()
    assert.equal(log.read().status, 'loading')
    world.clock.advance(499)
    assert.equal(log.read().status, 'loading')
    world.clock.advance(1)
    assert.equal(log.read().status, 'error')
    assert.match(log.read().error, /could not open/i)
    assert.equal(log.read().path, path)
    log.setProfile('ready')
    log.retryLog()
    world.clock.advance(200)
    log.closeLog()
    world.clock.advance(300)
    assert.equal(log.read().status, 'closed')
    log.openLog()
    world.clock.advance(500)
    assert.equal(log.read().status, 'ready')
    assert.match(log.read().content, /simulated/i)
    assert.equal(log.read().path, path)
    log.closeLog()
    log.openLog()
    world.simulateRestart()
    world.clock.advance(500)
    assert.equal(log.read().status, 'closed')
  } finally {
    world.close()
  }
})
