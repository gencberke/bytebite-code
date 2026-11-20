import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'

async function turns(controller) {
  const page = await controller.source.historyReader.turns(controller.read().selected, { kind: 'latest' })
  assert.equal(page.hasOlder, false)
  return page.entries
}
async function items(controller, turnId) {
  const page = await controller.source.historyReader.items(controller.read().selected, turnId, 'all', { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}
async function requests(controller, turnId) {
  const page = await controller.source.historyReader.requests(controller.read().selected, turnId, { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected platform operation')
  }
}

async function fixture() {
  const world = new MockWorld(41, 'ready', 'm1')
  let controller = new SessionController(createMockSessionSource(world), platform)
  await setImmediate()
  return {
    world,
    get controller() {
      return controller
    },
    async remount(id) {
      controller.close()
      controller = new SessionController(createMockSessionSource(world), platform)
      await controller.select(id)
      await setImmediate()
    },
    close() {
      controller.close()
      world.close()
    }
  }
}

async function start(controller) {
  controller.setDraft('Start work')
  await controller.send()
  await setImmediate()
  assert.ok(controller.read().selected)
  return controller.read().selected
}

test('reselecting history opens the latest three Turns and ignores an older selection read', async () => {
  const f = await fixture()
  try {
    const saved = f.controller.read().snapshot.sessions[0].id
    await f.controller.select(saved)
    const latestBoundary = f.controller.read().history.sessions[saved].firstVisiblePosition
    f.world.history.loadOlder(saved)
    f.world.clock.advance(200)
    await f.controller.openDraft()
    await f.controller.select(saved)
    const reopened = f.controller.read().history.sessions[saved]
    assert.equal(reopened.firstVisiblePosition, latestBoundary)
    assert.equal(reopened.loading, false)
    f.world.history.loadOlder(saved)
    f.world.clock.advance(300)
    assert.equal(f.controller.read().history.sessions[saved].loading, true)
    assert.equal(f.controller.read().history.sessions[saved].firstVisiblePosition, latestBoundary)
    f.world.clock.advance(200)
    assert.equal(f.controller.read().history.sessions[saved].loading, false)
    assert.ok(f.controller.read().history.sessions[saved].firstVisiblePosition < latestBoundary)
    await f.controller.openDraft()
    await f.controller.select(saved)
    assert.equal(f.controller.read().history.sessions[saved].firstVisiblePosition, latestBoundary)
  } finally {
    f.close()
  }
})

test('recreating the renderer preserves the active world and history without another Turn', async () => {
  const f = await fixture()
  try {
    const id = await start(f.controller)
    f.world.clock.advance(400)
    const before = await turns(f.controller)
    const beforeItems = await items(f.controller, before[0].id)
    const epoch = f.controller.read().snapshot.epoch
    await f.remount(id)
    assert.equal(f.controller.read().snapshot.epoch, epoch)
    assert.deepEqual(await turns(f.controller), before)
    assert.deepEqual(await items(f.controller, before[0].id), beforeItems)
    assert.equal((await turns(f.controller)).length, 1)
    f.world.clock.advance(1400)
    assert.equal(f.controller.read().control.pendingRequests[0].status, 'pending')
    assert.equal((await turns(f.controller)).length, 1)
  } finally {
    f.close()
  }
})

test('app restart closes pending requests, discards partial items and pauses queued work', async (t) => {
  for (const requestType of ['approval', 'question'])
    await t.test(requestType, async () => {
      const f = await fixture()
      try {
        const id = await start(f.controller)
        f.controller.setDraft('Queued work')
        await f.controller.send('queue')
        f.world.clock.advance(1800)
        if (requestType === 'question') {
          const approval = f.controller.read().control.pendingRequests[0]
          await f.controller.answer(approval.id, approval.options[0].id)
          f.world.clock.advance(1000)
        }
        const turnId = f.controller.read().control.latestTurn.id
        const request =
          requestType === 'approval'
            ? f.controller.read().control.pendingRequests.find((r) => r.status === 'pending' && !r.question)
            : f.controller.read().conversation.questions.find((q) => q.status === 'pending')
        assert.ok(request)
        const epoch = f.controller.read().snapshot.epoch
        f.world.simulateRestart()
        await f.remount(id)
        const state = f.controller.read()
        assert.notEqual(state.snapshot.epoch, epoch)
        assert.equal(state.control.latestTurn.status, 'interrupted')
        assert.equal((await requests(f.controller, turnId)).find((r) => r.id === request.id).status, 'expired')
        assert.ok((await items(f.controller, turnId)).every((item) => item.completed))
        assert.equal(state.history.sessions[id].recovery.turnId, turnId)
        assert.equal(state.workControl.sessions[id].queue.length, 1)
        assert.ok(state.workControl.sessions[id].pausedReason)
        f.world.clock.advance(10000)
        assert.equal((await turns(f.controller)).length, 1)
      } finally {
        f.close()
      }
    })
  await t.test('partial stream', async () => {
    const f = await fixture()
    try {
      const id = await start(f.controller)
      f.world.clock.advance(400)
      assert.ok((await items(f.controller, f.controller.read().control.latestTurn.id)).some((item) => !item.completed))
      f.world.simulateRestart()
      await f.remount(id)
      assert.ok((await items(f.controller, f.controller.read().control.latestTurn.id)).every((item) => item.completed))
    } finally {
      f.close()
    }
  })
})

test('continuation retains interrupted settings and cancellation fences the countdown', async () => {
  const f = await fixture()
  try {
    await f.controller.workAction(() =>
      f.world.workControl.configureDraft(
        {
          runtimeMode: 'read-only',
          interactionMode: 'plan'
        },
        f.controller.commandId()
      )
    )
    const id = await start(f.controller)
    const original = structuredClone(f.controller.read().control.latestTurn)
    f.world.settings.update({ autoContinue: true })
    f.world.clock.advance(300)
    f.world.simulateRestart()
    await f.remount(id)
    f.controller.configureWork({
      selection: { provider: 'Codex', model: 'gpt-6-luna', effort: 'low' },
      runtimeMode: 'full-access',
      interactionMode: 'default'
    })
    assert.ok(f.controller.read().history.sessions[id].recovery.autoContinueAt)
    assert.equal((await f.world.history.cancelContinuation(id, f.controller.commandId())).accepted, true)
    f.world.clock.advance(10000)
    assert.equal((await turns(f.controller)).length, 1)
    assert.equal((await f.world.history.continue(id, f.controller.commandId())).accepted, true)
    const continued = f.controller.read().control.latestTurn
    assert.equal(continued.modelProvider.preview, original.modelProvider.preview)
    assert.equal(continued.modelId.preview, original.modelId.preview)
    assert.equal(continued.modelEffort.preview, original.modelEffort.preview)
    assert.equal(continued.runtimeMode.preview, original.runtimeMode.preview)
    await f.controller.stop()
    f.world.clock.advance(10000)
    assert.equal((await turns(f.controller)).length, 2)
    assert.equal(f.controller.read().control.latestTurn.status, 'interrupted')
  } finally {
    f.close()
  }
})

test('unavailable storage, runtime or provider blocks work while saved history remains readable', async (t) => {
  for (const profile of /** @type {Parameters<MockWorld['setRecoveryProfile']>[0][]} */ ([
    'storage-failure',
    'runtime-loss',
    'provider-unavailable'
  ]))
    await t.test(profile, async () => {
      const f = await fixture()
      try {
        const id = await start(f.controller)
        f.world.simulateRestart()
        await f.remount(id)
        const saved = await turns(f.controller)
        const savedItems = await items(f.controller, saved[0].id)
        f.world.setRecoveryProfile(profile)
        assert.ok(f.controller.block)
        f.controller.setDraft('Must not start')
        await f.controller.send()
        const receipt = await f.world.history.continue(id, f.controller.commandId())
        assert.equal(receipt.accepted, false)
        assert.deepEqual(await turns(f.controller), saved)
        assert.deepEqual(await items(f.controller, saved[0].id), savedItems)
        assert.equal(f.controller.read().history.sessions[id].recovery.turnId, saved[0].id)
      } finally {
        f.close()
      }
    })
})

test('recovery cannot start alongside another Session in the same workspace', async () => {
  const f = await fixture()
  try {
    const saved = f.world.snapshot().sessions[0]
    await f.controller.select(saved.id)
    f.controller.setDraft('Work in Ledger')
    await f.controller.send()
    f.world.simulateRestart()
    await f.remount(saved.id)
    await f.controller.openDraft()
    await f.controller.chooseTarget(saved.workspace, saved.projectId)
    f.world.clock.advance(500)
    await start(f.controller)
    const receipt = await f.world.history.continue(saved.id, f.controller.commandId())
    assert.equal(receipt.accepted, false)
    assert.equal(f.world.sessions.get(saved.id).turns.at(-1).status, 'interrupted')
    assert.equal(
      [...f.world.sessions.values()].filter(
        (s) => s.workspace === saved.workspace && s.turns.at(-1).status === 'working'
      ).length,
      1
    )
  } finally {
    f.close()
  }
})

test('restart drops transient Items from previously stopped Turns without continuing them', async () => {
  const f = await fixture()
  try {
    const id = await start(f.controller)
    f.world.clock.advance(400)
    await f.controller.stop()
    f.world.clock.advance(1000)
    assert.ok(f.world.detail(id).session.items.some((item) => !item.completed))
    f.world.settings.update({ autoContinue: true })
    f.world.clock.advance(300)
    f.world.simulateRestart()
    assert.ok(f.world.detail(id).session.items.every((item) => item.completed))
    f.world.clock.advance(10000)
    assert.equal(f.world.detail(id).session.turns.length, 1)
    assert.equal(f.world.history.read().sessions[id].recovery, undefined)
  } finally {
    f.close()
  }
})

test('restart expires unconfirmed submitted answers and preserves delivery uncertainty', async (t) => {
  for (const kind of ['approval', 'question'])
    await t.test(kind, async () => {
      const f = await fixture()
      try {
        const id = await start(f.controller)
        f.world.clock.advance(1800)
        const approval = f.world.detail(id).session.requests[0]
        await f.controller.answer(approval.id, approval.options[0].id)
        let requestId = approval.id
        if (kind === 'question') {
          f.world.clock.advance(1000)
          const request = f.world.conversation.read().questions.find((q) => q.status === 'pending')
          requestId = request.id
          const answers = request.questions.map((question) => ({
            questionId: question.id,
            optionIds: question.optional ? [] : [question.options[0].id],
            text: ''
          }))
          assert.equal(
            (await f.world.conversation.answer(request.id, answers, f.controller.commandId())).accepted,
            true
          )
        }
        f.world.simulateRestart()
        f.world.clock.advance(2000)
        const receipt =
          kind === 'approval'
            ? f.world.detail(id).session.requests.find((r) => r.id === requestId)
            : f.world.conversation.read().questions.find((r) => r.id === requestId)
        assert.equal(receipt.status, 'expired')
        assert.equal(receipt.uncertain, true)
        assert.equal(f.world.detail(id).session.turns.length, 1)
      } finally {
        f.close()
      }
    })
})
