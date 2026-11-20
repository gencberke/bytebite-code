import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'

async function turnAt(controller, position) {
  const reader = controller.source.historyReader,
    id = controller.read().selected
  let page = await reader.turns(id, { kind: 'first' })
  while (page.entries.at(-1)?.position < position && page.hasNewer)
    page = await reader.turns(id, { kind: 'after', cursor: page.afterCursor })
  const turn = page.entries.find((entry) => entry.position === position)
  assert.ok(turn, `Turn ${position} must exist`)
  return turn
}
async function latestTurns(controller) {
  const page = await controller.source.historyReader.turns(controller.read().selected, { kind: 'latest' })
  assert.equal(page.hasOlder, false)
  return page.entries
}
async function turnItems(controller, turnId) {
  const page = await controller.source.historyReader.items(controller.read().selected, turnId, 'all', { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected host access')
  }
}
const sample = (name) => ({ name, type: 'text/plain', size: 3, sample: { text: name } })
async function fixture(wrapSource = (source) => source) {
  const world = new MockWorld(91, 'ready', 'm1')
  const controller = new SessionController(wrapSource(createMockSessionSource(world)), platform)
  await setImmediate()
  return {
    world,
    controller,
    close() {
      controller.close()
      world.close()
    }
  }
}
async function send(controller, text) {
  controller.setDraft(text)
  await controller.send()
  await setImmediate()
}
async function stop(world, controller) {
  await controller.stop()
  world.clock.advance(500)
}
async function sendAttachment(world, controller, name) {
  controller.intakeAttachments('select', [sample(name)])
  world.clock.advance(500)
  await send(controller, name)
  return controller.read().control.latestTurn.id
}
async function workspacePaths(world, sessionId) {
  await world.workspaces.preview(sessionId, { name: 'Destination' })
  const paths = world.workspaces
    .read()
    .move.files.map((file) => file.path)
    .sort()
  world.workspaces.dismiss()
  return paths
}

test('mock restore removes the selected and later work across the same world and permits new work', async () => {
  const { world, controller, close } = await fixture()
  try {
    const retained = await sendAttachment(world, controller, 'retained.txt')
    const id = controller.read().selected
    await stop(world, controller)
    assert.equal(world.changes.initializeGit(id), true)
    world.clock.advance(500)
    const beforePaths = await workspacePaths(world, id)
    const target = await sendAttachment(world, controller, 'target.txt')
    await stop(world, controller)
    const later = await sendAttachment(world, controller, 'later.txt')
    controller.setDraft('Pending queue')
    await controller.send('queue')
    world.clock.advance(1800)
    const approval = controller
      .read()
      .control.pendingRequests.find(
        (request) => request.turnId === later && request.status === 'pending' && !request.question
      )
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
    const question = controller
      .read()
      .conversation.questions.find((entry) => entry.turnId === later && entry.status === 'pending')
    assert.ok(question)
    controller.setQuestionDraft(question.id, { step: 1, answers: [] })
    world.simulateRestart()
    assert.equal(controller.read().history.sessions[id].recovery.turnId, later)
    await controller.action({
      kind: 'renameSession',
      commandId: controller.commandId(),
      sessionId: id,
      title: 'Manual title'
    })
    controller.setDraft('Keep this unsent draft')
    controller.intakeAttachments('paste', [sample('unsent.txt')])
    world.clock.advance(500)
    const oldRetainedItems = await turnItems(controller, retained)
    const oldPaths = await workspacePaths(world, id)
    assert.ok(oldPaths.length > beforePaths.length)
    world.changes.selectScope(id, target)
    controller.previewRevert(target)
    const preview = controller.read().revert.operation
    assert.equal(preview.phase, 'inspect')
    assert.equal(preview.position, 1)
    assert.equal(preview.laterTurnCount, 1)
    assert.equal(preview.queuedWorkCount, 1)
    assert.ok(preview.affectedPaths.includes('src/workspace-2.ts'))
    assert.match(preview.notice, /simulation only/i)
    assert.match(preview.mockBackupDestination, /^\/mock\//)
    controller.confirmRevert()
    assert.equal(controller.read().revert.operation.phase, 'backing-up')
    assert.match(controller.read().workControl.sessions[id].pausedReason, /revert/i)
    assert.equal(controller.read().workControl.sessions[id].queue.length, 1)
    const blocked = await world.submit({
      kind: 'sendMessage',
      commandId: world.id(),
      sessionId: id,
      text: 'During restore'
    })
    assert.equal(blocked.accepted, false)
    world.clock.advance(500)
    assert.equal(controller.read().revert.operation.phase, 'restoring')
    world.clock.advance(500)
    assert.equal(controller.read().revert.operation.phase, 'success')
    await setImmediate()
    const summary = controller.read().control.summary
    assert.equal(summary.id, id)
    assert.equal(summary.title, 'Manual title')
    assert.deepEqual(
      (await latestTurns(controller)).map((turn) => turn.id),
      [retained]
    )
    assert.deepEqual(await turnItems(controller, retained), oldRetainedItems)
    for (const turnId of [target, later])
      await assert.rejects(
        controller.source.historyReader.requests(id, turnId, { kind: 'first' }),
        (error) => /** @type {{ code?: string }} */ (error).code === 'entityNotFound'
      )
    assert.equal(
      controller.read().conversation.questions.some((entry) => [target, later].includes(entry.turnId)),
      false
    )
    assert.equal(controller.read().conversation.progress[later], undefined)
    assert.equal(controller.read().questionDrafts[question.id], undefined)
    assert.equal(controller.read().history.sessions[id].recovery, undefined)
    assert.equal(controller.read().workControl.sessions[id].queue.length, 0)
    assert.equal(controller.read().changes.sessions[id].selectedScope, 'all')
    assert.equal(
      controller.read().changes.sessions[id].turns.some((turn) => [target, later].includes(turn.turnId)),
      false
    )
    assert.deepEqual(controller.read().changes.sessions[id].data, { kind: 'ready', files: [] })
    assert.deepEqual(
      controller.composer.read().attachments.saved.map((item) => item.turnId),
      [retained]
    )
    assert.equal(controller.composer.readDraft({ kind: 'session', id: id }), 'Keep this unsent draft')
    assert.equal(controller.draftAttachments[0].name, 'unsent.txt')
    assert.deepEqual(await workspacePaths(world, id), beforePaths)
    world.clock.advance(20000)
    assert.deepEqual(
      (await latestTurns(controller)).map((turn) => turn.id),
      [retained]
    )
    controller.dismissRevert()
    controller.removeAttachment(controller.draftAttachments[0].id)
    await controller.send()
    assert.equal((await latestTurns(controller)).length, 2)
    assert.equal(controller.read().control.latestTurn.userMessage.text.preview, 'Keep this unsent draft')
  } finally {
    close()
  }
})

test('cancel and unsupported rollback leave the world untouched; Claude defaults unsupported', async () => {
  const { world, controller, close } = await fixture()
  try {
    const id = [...world.sessions.keys()][0]
    await controller.select(id)
    const turn = await turnAt(controller, 2)
    const before = structuredClone(world.detail(id).session)
    controller.previewRevert(turn.id)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.cancelRevert()
    world.clock.advance(2000)
    assert.deepEqual(world.detail(id).session, before)
    world.revert.setProfile('unsupported')
    controller.previewRevert(turn.id)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /rollback.*unavailable/i)
    controller.confirmRevert()
    world.clock.advance(2000)
    assert.deepEqual(world.detail(id).session, before)
    world.revert.setProfile('provider-default')
    await controller.openDraft()
    await world.providers.select('claude-default', world.id())
    await send(controller, 'Claude work')
    const claude = controller.read().selected
    await stop(world, controller)
    world.changes.initializeGit(claude)
    world.clock.advance(500)
    await send(controller, 'Tracked Claude work')
    await stop(world, controller)
    const tracked = controller.read().control.latestTurn
    controller.previewRevert(tracked.id)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    world.revert.setProfile('supported')
    controller.previewRevert(tracked.id)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.cancelRevert()
  } finally {
    close()
  }
})

test('new work, navigation and delayed callbacks cannot apply a stale confirmation', async () => {
  const { world, controller, close } = await fixture()
  try {
    const id = [...world.sessions.keys()][0]
    await controller.select(id)
    const target = (await turnAt(controller, 2)).id
    controller.previewRevert(target)
    const newWork = await world.submit({
      kind: 'sendMessage',
      commandId: world.id(),
      sessionId: id,
      text: 'New work while inspecting'
    })
    assert.equal(newWork.accepted, true)
    controller.confirmRevert()
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /work|workspace|changed/i)
    const withWork = structuredClone(world.detail(id).session.turns)
    world.clock.advance(5000)
    assert.deepEqual(world.detail(id).session.turns, withWork)
    await stop(world, controller)
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.confirmRevert()
    world.clock.advance(500)
    assert.equal(controller.read().revert.operation.phase, 'restoring')
    const beforeNavigation = structuredClone(world.detail(id).session)
    await controller.openDraft()
    world.clock.advance(5000)
    assert.equal(controller.read().revert.operation, undefined)
    assert.deepEqual(world.detail(id).session, beforeNavigation)
  } finally {
    close()
  }
})

test('another Session working in the shared workspace blocks the preview', async () => {
  const { world, controller, close } = await fixture()
  try {
    const saved = world.snapshot().sessions[0]
    await controller.select(saved.id)
    const target = (await turnAt(controller, 0)).id
    await controller.openDraft()
    await controller.chooseTarget(saved.workspace, saved.projectId)
    world.clock.advance(500)
    await send(controller, 'Other Session work')
    await controller.select(saved.id)
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /stop all work/i)
    controller.confirmRevert()
    assert.equal(world.detail(saved.id).session.turns.length, 7)
    const other = [...world.sessions.values()].find((session) => session.id !== saved.id)
    await world.submit({ kind: 'interrupt', commandId: world.id(), sessionId: other.id, turnId: other.turns[0].id })
    world.clock.advance(500)
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /baseline.*unavailable/i)
  } finally {
    close()
  }
})

test('confirm fences a scheduled queue and cancellation resumes the original pending work', async () => {
  const { world, controller, close } = await fixture()
  try {
    const id = [...world.sessions.keys()][0]
    await controller.select(id)
    const target = (await turnAt(controller, 4)).id
    await send(controller, 'Current work')
    controller.setDraft('Next queued work')
    await controller.send('queue')
    world.clock.advance(1800)
    const approval = controller
      .read()
      .control.pendingRequests.find((request) => request.status === 'pending' && !request.question)
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
    const question = controller.read().conversation.questions.find((entry) => entry.status === 'pending')
    await controller.cancelQuestion(question.id)
    world.clock.advance(1200)
    assert.equal(controller.read().workControl.sessions[id].queue.length, 1)
    assert.equal(controller.read().workControl.sessions[id].pausedReason, undefined)
    controller.previewRevert(target)
    controller.confirmRevert()
    world.clock.advance(500)
    assert.equal(controller.read().revert.operation.phase, 'restoring')
    assert.equal(controller.read().control.latestTurn.status, 'completed')
    assert.equal(controller.read().workControl.sessions[id].queue.length, 1)
    controller.cancelRevert()
    world.clock.advance(100)
    assert.equal(controller.read().control.latestTurn.userMessage.text.preview, 'Next queued work')
    assert.equal(controller.read().control.latestTurn.status, 'working')
    world.clock.advance(1000)
    assert.equal(controller.read().control.latestTurn.position, 8)
  } finally {
    close()
  }
})

test('untracked and active Turns cannot be targets', async () => {
  const { world, controller, close } = await fixture()
  try {
    await send(controller, 'Untracked work')
    const id = controller.read().selected
    const turn = controller.read().control.latestTurn
    controller.previewRevert(turn.id)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /settled, tracked/i)
    await stop(world, controller)
    controller.previewRevert(turn.id)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.equal(world.detail(id).session.turns.length, 1)
  } finally {
    close()
  }
})

test('a delayed send invalidates the preview and cannot race a confirmation', async () => {
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const { world, controller, close } = await fixture((source) => ({
    ...source,
    async submit(command) {
      if (command.kind === 'sendMessage') await gate
      return source.submit(command)
    }
  }))
  try {
    const id = [...world.sessions.keys()][0]
    await controller.select(id)
    const target = (await turnAt(controller, 2)).id
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.setDraft('Delayed work')
    const sending = controller.send()
    assert.equal(controller.read().revert.operation, undefined)
    controller.previewRevert(target)
    controller.confirmRevert()
    assert.equal(controller.read().revert.operation, undefined)
    world.clock.advance(2000)
    assert.equal(world.detail(id).session.turns.length, 7)
    release()
    await sending
    assert.equal(world.detail(id).session.turns.length, 8)
    assert.equal(world.detail(id).session.turns.at(-1).status, 'working')
  } finally {
    release()
    close()
  }
})

test('a workspace move started after inspection makes the confirmation unavailable', async () => {
  const { world, controller, close } = await fixture()
  try {
    await send(controller, 'Initial work')
    const id = controller.read().selected
    await stop(world, controller)
    world.changes.initializeGit(id)
    world.clock.advance(500)
    await send(controller, 'Tracked work')
    await stop(world, controller)
    const target = controller.read().control.latestTurn.id
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    await world.workspaces.preview(id, { name: 'Moved Project' })
    await world.workspaces.confirm()
    assert.equal(world.workspaces.read().move.phase, 'moving')
    controller.confirmRevert()
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /move is in progress/i)
    world.clock.advance(2000)
    assert.equal(world.detail(id).session.turns.length, 2)
  } finally {
    close()
  }
})

test('storage or runtime loss blocks Revert at every phase without changing the queued world', async (t) => {
  for (const profile of /** @type {Parameters<MockWorld['setRecoveryProfile']>[0][]} */ ([
    'storage-failure',
    'runtime-loss'
  ])) {
    for (const timing of ['preview', 'confirm', 'backing-up', 'restoring']) {
      await t.test(`${profile} during ${timing}`, async () => {
        const { world, controller, close } = await fixture()
        try {
          const id = [...world.sessions.keys()][0]
          await controller.select(id)
          const target = (await turnAt(controller, 2)).id
          await send(controller, 'Work before recovery loss')
          controller.setDraft('Keep this queued work')
          await controller.send('queue')
          await stop(world, controller)
          const before = structuredClone({
            session: world.detail(id).session,
            changes: world.changes.read().sessions[id],
            history: world.history.read().sessions[id],
            conversation: world.conversation.read(),
            workControl: world.workControl.read().sessions[id],
            attachments: world.attachments.read()
          })
          assert.equal(before.workControl.queue.length, 1)
          assert.ok(before.workControl.pausedReason)
          const paths = await workspacePaths(world, id)

          if (timing === 'preview') world.setRecoveryProfile(profile)
          controller.previewRevert(target)
          if (timing !== 'preview') {
            assert.equal(controller.read().revert.operation.phase, 'inspect')
            if (timing === 'confirm') world.setRecoveryProfile(profile)
            controller.confirmRevert()
            if (timing === 'backing-up' || timing === 'restoring') {
              assert.equal(controller.read().revert.operation.phase, 'backing-up')
              if (timing === 'restoring') {
                world.clock.advance(500)
                assert.equal(controller.read().revert.operation.phase, 'restoring')
              }
              world.setRecoveryProfile(profile)
              world.clock.advance(500)
            }
          }
          const operation = controller.read().revert.operation
          assert.equal(operation.phase, 'unavailable')
          assert.match(
            operation.reason,
            profile === 'storage-failure' ? /storage.*unavailable/i : /could not be cleaned up/i
          )
          world.clock.advance(5000)
          assert.deepEqual(world.detail(id).session, before.session)
          assert.deepEqual(world.changes.read().sessions[id], before.changes)
          assert.deepEqual(world.history.read().sessions[id], before.history)
          assert.deepEqual(world.conversation.read(), before.conversation)
          assert.deepEqual(world.workControl.read().sessions[id], before.workControl)
          assert.deepEqual(world.attachments.read(), before.attachments)
          assert.deepEqual(await workspacePaths(world, id), paths)
        } finally {
          close()
        }
      })
    }
  }
})

test('bound provider and conversation unavailability block Revert at every phase', async (t) => {
  for (const failure of ['removed', 'missing', 'signed-out', 'provider-unavailable', 'read-only']) {
    for (const timing of ['preview', 'confirm', 'backing-up', 'restoring']) {
      await t.test(`${failure} during ${timing}`, async () => {
        const { world, controller, close } = await fixture()
        try {
          const id = [...world.sessions.keys()][0]
          await controller.select(id)
          const session = world.sessions.get(id)
          const target = session.turns[2].id
          const boundInstance = session.providerInstance
          await world.providers.select('claude-default', world.id())
          world.revert.setProfile('supported')
          const before = structuredClone({
            session: world.detail(id).session,
            changes: world.changes.read().sessions[id]
          })
          const paths = await workspacePaths(world, id)
          const makeUnavailable = async () => {
            if (failure === 'removed') {
              assert.equal((await world.providers.remove(boundInstance, world.id())).accepted, true)
            } else if (failure === 'missing' || failure === 'signed-out') {
              world.providers.setProfile(boundInstance, failure)
              if (timing === 'preview' || timing === 'confirm') world.clock.advance(500)
            } else world.setRecoveryProfile(/** @type {Parameters<MockWorld['setRecoveryProfile']>[0]} */ (failure))
            const reason = world.summary(session).continuationUnavailableReason
            assert.ok(reason)
            assert.equal(world.providers.read().selectedId, 'claude-default')
            assert.equal(session.providerInstance, boundInstance)
            return reason
          }
          let expectedReason
          if (timing === 'preview') expectedReason = await makeUnavailable()
          controller.previewRevert(target)
          if (timing !== 'preview') {
            assert.equal(controller.read().revert.operation.phase, 'inspect')
            if (timing === 'confirm') expectedReason = await makeUnavailable()
            controller.confirmRevert()
            if (timing === 'backing-up' || timing === 'restoring') {
              assert.equal(controller.read().revert.operation.phase, 'backing-up')
              if (timing === 'restoring') {
                world.clock.advance(500)
                assert.equal(controller.read().revert.operation.phase, 'restoring')
              }
              expectedReason = await makeUnavailable()
              world.clock.advance(500)
            }
          }
          assert.equal(controller.read().revert.operation.phase, 'unavailable')
          assert.equal(controller.read().revert.operation.reason, expectedReason)
          world.clock.advance(2000)
          assert.deepEqual(world.detail(id).session, before.session)
          assert.deepEqual(world.changes.read().sessions[id], before.changes)
          assert.deepEqual(await workspacePaths(world, id), paths)
        } finally {
          close()
        }
      })
    }
  }
})

test('explicit Claude mock support still requires its bound instance and conversation reference', async () => {
  const { world, controller, close } = await fixture()
  try {
    await world.providers.select('claude-default', world.id())
    await send(controller, 'First Claude work')
    const id = controller.read().selected
    await stop(world, controller)
    world.changes.initializeGit(id)
    world.clock.advance(500)
    await send(controller, 'Tracked Claude work')
    await stop(world, controller)
    const target = controller.read().control.latestTurn.id
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    world.revert.setProfile('supported')
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    await world.providers.select('default', world.id())
    world.providers.setProfile('claude-default', 'signed-out')
    world.clock.advance(500)
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /signed out/i)
    world.providers.setProfile('claude-default', 'ready')
    world.clock.advance(500)
    world.setRecoveryProfile('read-only')
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'unavailable')
    assert.match(controller.read().revert.operation.reason, /no provider conversation reference/i)
    assert.equal(world.detail(id).session.providerInstance, 'claude-default')
  } finally {
    close()
  }
})

test('reverting the first tracked Claude Turn retains its bound model for display and later work', async () => {
  const { world, controller, close } = await fixture()
  try {
    await world.providers.select('claude-default', world.id())
    await controller.chooseTarget('/mock/ledger-api', 'ledger')
    world.clock.advance(500)
    await send(controller, 'Claude work in Ledger')
    const id = controller.read().selected
    await stop(world, controller)
    const first = controller.read().control.latestTurn
    assert.equal(first.modelProvider.preview, 'Claude')
    const captured = structuredClone(world.workControl.options(id).selection)
    world.revert.setProfile('supported')
    await world.providers.select('default', world.id())
    controller.previewRevert(first.id)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.confirmRevert()
    world.clock.advance(1000)
    assert.equal(controller.read().revert.operation.phase, 'success')
    await setImmediate()
    assert.equal(controller.read().control.latestTurn, null)
    assert.equal((await latestTurns(controller)).length, 0)
    const summary = controller.read().snapshot.sessions.find((entry) => entry.id === id)
    assert.equal(summary.provider, 'Claude')
    assert.deepEqual(summary.latestModelSelection, captured)
    controller.dismissRevert()
    await send(controller, 'Continue after mock restore')
    const next = controller.read().control.latestTurn
    assert.equal(next.status, 'working')
    assert.equal(next.modelProvider.preview, captured.provider)
    assert.equal(next.modelId.preview, captured.model)
    assert.equal(next.modelEffort?.preview ?? null, captured.effort)
  } finally {
    close()
  }
})
