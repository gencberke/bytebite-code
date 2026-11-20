import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const platform = { chooseWorkspace: async () => undefined, quit: async () => {} }
const gate = () => {
  let release
  const promise = new Promise((resolve) => {
    release = resolve
  })
  return { promise, release }
}

test('a nested reading anchor loads before the frozen history is replaced', async () => {
  const world = new MockWorld(124, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const pending = gate()
  const reads = []
  let blocked = false
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        async items(...args) {
          reads.push(args)
          const page = await base.historyReader.items(...args)
          if (blocked) await pending.promise
          return page
        }
      }
    },
    platform
  )
  try {
    await setImmediate()
    controller.setDraft('Create work for a nested reading anchor')
    await controller.send()
    world.clock.advance(1800)
    await setImmediate()
    const id = controller.read().selected
    const previous = controller.read().timeline
    const anchor = world.sessions.get(id).items.find((item) => item.work && previous.turns.entry(item.turnId))
    assert.ok(anchor, 'fixture has actual nested work in the visible window')
    await previous.items(anchor.turnId, 'all').request({ kind: 'around', anchorId: anchor.id })
    let emptiedWhileDisplayed = false
    const oldItems = previous.items(anchor.turnId, 'all')
    const unsubscribe = oldItems.subscribe(() => {
      if (controller.read().timeline === previous && oldItems.entries().length === 0) emptiedWhileDisplayed = true
    })
    controller.setHistoryAnchor(anchor.turnId, anchor.id)
    blocked = true
    controller.reloadHistory()
    await setImmediate()
    await setImmediate()
    assert.equal(controller.read().timeline, previous, 'validated old window remains until the nested anchor is loaded')
    assert.deepEqual(reads.at(-1).at(-1), { kind: 'around', anchorId: anchor.id })
    pending.release()
    await setImmediate()
    await setImmediate()
    assert.notEqual(controller.read().timeline, previous)
    unsubscribe()
    assert.equal(emptiedWhileDisplayed, false, 'retiring a frozen view never publishes an empty displayed collection')
    assert.ok(controller.read().timeline.items(anchor.turnId, 'all').entry(anchor.id))
    assert.equal(controller.historyReads.usage(), 0)
  } finally {
    pending.release()
    controller.close()
    world.close()
  }
})

test('history-only recovery keeps current controls advancing while its page is delayed', async () => {
  const world = new MockWorld(121, 'ready', 'm1')
  const base = createMockSessionSource(world)
  const pending = gate()
  let delayed = false,
    controlReads = 0
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        control: async (id) => {
          controlReads++
          if (delayed) await pending.promise
          return base.historyReader.control(id)
        },
        async turns(...args) {
          if (delayed) await pending.promise
          return base.historyReader.turns(...args)
        }
      }
    },
    platform
  )
  try {
    await setImmediate()
    controller.setDraft('Keep current work available')
    await controller.send()
    await setImmediate()
    const previous = controller.read().timeline
    const reads = controlReads
    delayed = true
    previous.suspend('Forced historical replay overflow')
    await setImmediate()
    assert.equal(controller.read().control?.latestTurn.status, 'working')
    world.clock.advance(1800)
    assert.equal(controller.read().control.pendingRequests.length, 1)
    assert.equal(controller.read().timeline, previous)
    await controller.stop()
    assert.equal(controller.read().control.latestTurn.status, 'stopping')
    assert.equal(controlReads, reads, 'history-only recovery does not re-read coherent control')
    pending.release()
    await setImmediate()
    assert.notEqual(controller.read().timeline, previous)
    assert.equal(controller.read().control.latestTurn.status, 'stopping')
  } finally {
    pending.release()
    controller.close()
    world.close()
  }
})

test('fresh resync snapshot reconciles a missed selected Session removal', async () => {
  const world = new MockWorld(122, 'ready', 'm1')
  const base = createMockSessionSource(world)
  let observer,
    blocked = false,
    holdPage = false
  const pending = gate()
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        async turns(...args) {
          const page = await base.historyReader.turns(...args)
          if (holdPage) await pending.promise
          return page
        }
      },
      connect(target) {
        observer = target
        return base.connect({
          ...target,
          event: (event) => {
            if (!blocked) target.event(event)
          },
          snapshot: (snapshot) => {
            if (!blocked) target.snapshot(snapshot)
          }
        })
      }
    },
    platform
  )
  try {
    await setImmediate()
    const id = world.snapshot().sessions[0].id
    await controller.select(id)
    await setImmediate()
    controller.setDraft('This Session is about to be removed')
    holdPage = true
    const edge = controller
      .read()
      .timeline.turns.windows()
      .find((window) => window.hasOlder)
    const late = controller.read().timeline.turns.request({ kind: 'before', cursor: edge.beforeCursor })
    await setImmediate()
    world.clock.advance(500)
    await setImmediate()
    blocked = true
    observer.resync()
    assert.equal(controller.read().error, undefined, 'an expected reconnect does not become a permanent action error')
    const result = await world.submit({ kind: 'deleteSession', commandId: world.id(), sessionId: id })
    assert.equal(result.accepted, true)
    observer.snapshot(world.snapshot())
    await setImmediate()
    assert.equal(controller.read().selected, undefined)
    assert.equal(controller.read().control, undefined)
    assert.equal(controller.read().timeline, undefined)
    assert.equal(controller.composer.readDraft({ kind: 'session', id }) !== undefined, false)
    assert.equal(controller.historyBudget.usage().bytes, 0)
    pending.release()
    assert.equal(await late, false)
    assert.equal(controller.read().timeline, undefined)
    assert.equal(controller.historyBudget.usage().bytes, 0)
  } finally {
    pending.release()
    controller.close()
    world.close()
  }
})

test('a removed reading anchor falls back to latest surviving history with an explanation', async () => {
  const world = new MockWorld(123, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  const send = async (text) => {
    controller.setDraft(text)
    await controller.send()
    await setImmediate()
  }
  const stop = async () => {
    await controller.stop()
    world.clock.advance(500)
  }
  try {
    await setImmediate()
    await send('Retained first Turn')
    const id = controller.read().selected
    const first = controller.read().control.latestTurn.id
    await stop()
    assert.equal(world.changes.initializeGit(id), true)
    world.clock.advance(500)
    await send('Turn to remove')
    const target = controller.read().control.latestTurn.id
    await stop()
    await controller.read().timeline.turns.request({ kind: 'latest' })
    assert.ok(
      controller
        .read()
        .timeline.turns.entries()
        .some((turn) => turn.id === target)
    )
    controller.setHistoryAnchor(target)
    controller.previewRevert(target)
    assert.equal(controller.read().revert.operation.phase, 'inspect')
    controller.confirmRevert()
    world.clock.advance(1000)
    await setImmediate()
    await setImmediate()
    assert.equal(controller.read().control.latestTurn.id, first)
    assert.deepEqual(
      controller
        .read()
        .timeline.turns.entries()
        .map((turn) => turn.id),
      [first]
    )
    assert.match(controller.read().error, /no longer available.*latest/i)
  } finally {
    controller.close()
    world.close()
  }
})

test('initial history failure is retryable without leaving the Session', async () => {
  const world = new MockWorld(130, 'ready', 'm1')
  const base = createMockSessionSource(world)
  let fail = true
  const windows = []
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        async turns(...args) {
          windows.push(args[1])
          if (fail) throw { code: 'readUnavailable', message: 'History is temporarily busy' }
          return base.historyReader.turns(...args)
        }
      }
    },
    platform
  )
  try {
    await setImmediate()
    const id = world.snapshot().sessions[0].id
    await controller.select(id)
    await setImmediate()
    assert.ok(controller.read().control, 'controls load independently')
    assert.equal(controller.read().timeline, undefined)
    assert.deepEqual(controller.read().historyRead, { pending: false, error: 'History is temporarily busy' })
    assert.equal(windows.length, 1, 'failure waits for explicit Retry')
    fail = false
    controller.reloadHistory()
    await setImmediate()
    await setImmediate()
    assert.equal(controller.read().selected, id)
    assert.ok(controller.read().timeline.turns.entries().length)
    assert.equal(controller.read().historyRead, undefined)
    assert.deepEqual(windows, [{ kind: 'latest' }, { kind: 'latest' }])
  } finally {
    controller.close()
    world.close()
  }
})

test('failed nested resync preserves the displayed anchor until Retry succeeds', async () => {
  const world = new MockWorld(131, 'ready', 'm1')
  const base = createMockSessionSource(world)
  let fail = false
  const windows = []
  const controller = new SessionController(
    {
      ...base,
      historyReader: {
        ...base.historyReader,
        async items(...args) {
          windows.push(args.at(-1))
          if (fail) throw { code: 'readUnavailable', message: 'Nested history is temporarily busy' }
          return base.historyReader.items(...args)
        }
      }
    },
    platform
  )
  try {
    await setImmediate()
    controller.setDraft('Create work for a failed nested reading anchor')
    await controller.send()
    world.clock.advance(1800)
    await setImmediate()
    const previous = controller.read().timeline
    const anchor = world.sessions
      .get(controller.read().selected)
      .items.find((item) => item.work && previous.turns.entry(item.turnId))
    const page = previous.items(anchor.turnId, 'all')
    await page.request({ kind: 'around', anchorId: anchor.id })
    const entries = page.entries()
    controller.setHistoryAnchor(anchor.turnId, anchor.id)
    fail = true
    previous.suspend('History stream needs resynchronization')
    await setImmediate()
    await setImmediate()
    assert.equal(controller.read().timeline, previous, 'a failed replacement must not retire the validated display')
    assert.deepEqual(page.entries(), entries)
    assert.deepEqual(controller.read().historyRead, { pending: false, error: 'Nested history is temporarily busy' })
    fail = false
    controller.reloadHistory()
    await setImmediate()
    await setImmediate()
    assert.notEqual(controller.read().timeline, previous)
    assert.ok(controller.read().timeline.items(anchor.turnId, 'all').entry(anchor.id))
    assert.deepEqual(windows.slice(-2), [
      { kind: 'around', anchorId: anchor.id },
      { kind: 'around', anchorId: anchor.id }
    ])
    assert.equal(controller.read().historyRead, undefined)
  } finally {
    controller.close()
    world.close()
  }
})
