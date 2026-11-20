import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { CommandReceipt } from '../../../apps/desktop/src/generated/contracts.ts' */

const platform = { chooseWorkspace: async () => undefined }

test('loading an older Turn leaves latest working controls and Stop on the current Turn', async () => {
  const world = new MockWorld(108, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    const id = world.snapshot().sessions[0].id
    await controller.select(id)
    await setImmediate()
    controller.setDraft('New work')
    await controller.send()
    await setImmediate()
    const view = controller.read().timeline
    const latest = controller.read().control.latestTurn
    assert.equal(latest.status, 'working')
    const edge = view.turns.windows().find((window) => window.hasOlder)
    assert.ok(edge)
    const older = view.turns.request({ kind: 'before', cursor: edge.beforeCursor })
    await setImmediate()
    world.clock.advance(500)
    assert.equal(await older, true)
    assert.ok(view.turns.entries()[0].position < latest.position)
    assert.equal(controller.read().control.latestTurn.id, latest.id)
    assert.equal(controller.block.kind, 'turn-working')
    await controller.stop()
    assert.equal(controller.read().control.latestTurn.id, latest.id)
    assert.equal(controller.read().control.latestTurn.status, 'stopping')
  } finally {
    controller.close()
    world.close()
  }
})

test('a delayed old selection control cannot overwrite the newly selected Session', async () => {
  const world = new MockWorld(109, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const saved = world.snapshot().sessions[0].id
  let release,
    delayed = false
  const gate = new Promise((resolve) => {
    release = resolve
  })
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        async control(id) {
          const value = await base.historyReader.control(id)
          if (delayed && id === saved) await gate
          return value
        }
      }
    },
    platform
  )
  try {
    await setImmediate()
    controller.setDraft('Separate session')
    await controller.send()
    await setImmediate()
    const active = controller.read().selected
    delayed = true
    await controller.select(saved)
    await setImmediate()
    assert.equal(controller.read().selected, saved)
    assert.equal(controller.read().control, undefined)
    await controller.select(active)
    await setImmediate()
    assert.equal(controller.read().control.sessionId, active)
    release()
    await setImmediate()
    assert.equal(controller.read().selected, active)
    assert.equal(controller.read().control.sessionId, active)
    assert.equal(controller.read().timeline.scope.sessionId, active)
  } finally {
    release()
    controller.close()
    world.close()
  }
})

test('a third rapid selection automatically loads after four retired reads settle', async () => {
  const world = new MockWorld(110, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const gates = new Map()
  let armed = false,
    running = 0,
    maximum = 0
  const read = async (kind, id, ...args) => {
    running++
    maximum = Math.max(maximum, running)
    try {
      if (armed && gates.has(id)) await gates.get(id).promise
      return await base.historyReader[kind](id, ...args)
    } finally {
      running--
    }
  }
  const source = {
    ...base,
    historyReader: {
      ...base.historyReader,
      control: (id) => read('control', id),
      turns: (id, window) => read('turns', id, window)
    }
  }
  const controller = new SessionController(source, platform)
  const gate = () => {
    let release
    const promise = new Promise((resolve) => {
      release = resolve
    })
    return { promise, release }
  }
  try {
    await setImmediate()
    const a = world.snapshot().sessions[0].id
    controller.setDraft('Second session')
    await controller.send()
    await setImmediate()
    const b = controller.read().selected
    await controller.stop()
    world.clock.advance(500)
    await controller.openDraft()
    await controller.chooseTarget('/mock/workspaces/third', null)
    world.clock.advance(500)
    controller.setDraft('Third session')
    await controller.send()
    await setImmediate()
    const c = controller.read().selected
    assert.ok(c, `third session missing: ${JSON.stringify(controller.block)} / ${controller.read().error}`)
    await controller.stop()
    world.clock.advance(500)
    const first = gate(),
      second = gate()
    gates.set(a, first)
    gates.set(b, second)
    armed = true
    await controller.select(a)
    await setImmediate()
    await controller.select(b)
    await setImmediate()
    assert.equal(running, 4)
    await controller.select(c)
    await setImmediate()
    assert.equal(controller.read().selected, c)
    assert.equal(controller.read().control, undefined)
    first.release()
    second.release()
    await setImmediate()
    await setImmediate()
    assert.ok(
      controller.read().control,
      `missing control: ${controller.read().error}; reads=${running}, max=${maximum}; ids=${a}/${b}/${c}; timeline=${controller.read().timeline?.scope.sessionId}`
    )
    assert.equal(controller.read().control.sessionId, c)
    assert.equal(controller.read().timeline.scope.sessionId, c)
    assert.ok(controller.read().timeline.turns.entries().length)
    assert.equal(maximum, 4)
  } finally {
    for (const gate of gates.values()) gate.release()
    controller.close()
    world.close()
  }
})

test('restart actions are scoped to the selected interrupted Turn through real command inputs', async () => {
  const world = new MockWorld(111, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const id = world.snapshot().sessions[0].id
  const sent = []
  const source = {
    ...base,
    history: undefined,
    historyReader: {
      ...base.historyReader,
      async control(sessionId) {
        const value = await base.historyReader.control(sessionId)
        return {
          ...value,
          latestTurn: { ...value.latestTurn, status: /** @type {const} */ ('interrupted') },
          runtimePresent: false,
          restartContinuation: {
            sessionId,
            turnId: value.latestTurn.id,
            reason: 'Work may have taken effect',
            canContinue: true,
            autoContinueAt: 10_000
          }
        }
      }
    },
    /** @returns {Promise<CommandReceipt>} */
    submit(command) {
      if (!['continueInterruptedTurn', 'cancelRestartContinuation'].includes(command.kind)) return base.submit(command)
      sent.push(command)
      return Promise.resolve(partialWire({ accepted: true }))
    }
  }
  const controller = new SessionController(source, platform)
  try {
    await controller.select(id)
    await setImmediate()
    const offer = controller.restartContinuation
    assert.equal(offer.sessionId, id)
    await controller.continueRestart(id, 'obsolete-turn')
    await controller.cancelRestart('wrong-session', offer.turnId)
    assert.deepEqual(sent, [])
    await controller.cancelRestart(id, offer.turnId)
    await controller.continueRestart(id, offer.turnId)
    assert.deepEqual(
      sent.map(({ kind, sessionId, turnId }) => ({ kind, sessionId, turnId })),
      [
        { kind: 'cancelRestartContinuation', sessionId: id, turnId: offer.turnId },
        { kind: 'continueInterruptedTurn', sessionId: id, turnId: offer.turnId }
      ]
    )
    assert.notEqual(sent[0].commandId, sent[1].commandId)
    await controller.openDraft()
    await controller.continueRestart(id, offer.turnId)
    assert.equal(sent.length, 2)
  } finally {
    controller.close()
    world.close()
  }
})
