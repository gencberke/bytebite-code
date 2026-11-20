import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../../../apps/desktop/src/mock/history-reader.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'
import { SessionHistoryState } from '../../../apps/desktop/src/app/session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../../apps/desktop/src/app/history-cache-budget.ts'
/** @import { HistoryWindow } from '../../../apps/desktop/src/generated/contracts.ts' */

const observer = { snapshot() {}, event() {}, resync() {}, error() {} }

test('source older reads wait 500ms, fail locally and retry using the real cursor', async () => {
  const world = new MockWorld(174, 'ready', 'm1')
  const source = createMockSessionSource(world),
    connection = source.connect(observer)
  const id = world.snapshot().sessions[0].id
  await connection.select(id)
  const initial = await source.historyReader.turns(id, { kind: 'latest' })
  /** @type {HistoryWindow} */
  const before = { kind: 'before', cursor: initial.beforeCursor }
  const bare = await createMockHistoryReader(world).turns(id, before)
  assert.equal(bare.entries.length, 1)
  world.history.setProfile('older-failure')
  let settled = false
  const failed = source.historyReader.turns(id, before).finally(() => {
    settled = true
  })
  world.clock.advance(499)
  await Promise.resolve()
  assert.equal(settled, false)
  world.clock.advance(1)
  await assert.rejects(failed, /Could not load older/)
  assert.equal(world.history.read().sessions[id].firstVisiblePosition, initial.entries[0].position)
  world.history.setProfile('ready')
  const retried = source.historyReader.turns(id, before)
  world.clock.advance(500)
  assert.deepEqual((await retried).entries, bare.entries)
  assert.equal(world.history.read().sessions[id].firstVisiblePosition, initial.entries[0].position)
  connection.close()
  world.close()
})

test('navigation and close settle delayed reads, and retired page cannot install late data', async () => {
  const world = new MockWorld(175, 'ready', 'm1')
  const source = createMockSessionSource(world),
    connection = source.connect(observer)
  const id = world.snapshot().sessions[0].id
  await connection.select(id)
  const reads = new HistoryReadPool()
  const view = new SessionHistoryState(
    source.historyReader,
    world.snapshot().epoch,
    id,
    new HistoryCacheBudget(),
    reads,
    () => {},
    () => {},
    () => {}
  )
  await view.open()
  const cursor = view.turns.windows()[0].beforeCursor
  const old = view.turns.request({ kind: 'before', cursor })
  await setImmediate()
  assert.equal(reads.usage(), 1)
  view.close()
  await connection.select()
  await assert.rejects(old, /interrupted/)
  assert.deepEqual(view.turns.entries(), [])
  assert.equal(reads.usage(), 0)
  await connection.select(id)
  const next = source.historyReader.turns(id, { kind: 'before', cursor })
  world.clock.advance(500)
  assert.equal((await next).entries.length, 1)
  const closing = source.historyReader.turns(id, { kind: 'before', cursor })
  connection.close()
  await assert.rejects(closing, /interrupted/)
  world.close()
})

test('reset at the initial clock time promptly retires delayed reads without poisoning a retry', async () => {
  const world = new MockWorld(176, 'ready', 'm1')
  const source = createMockSessionSource(world),
    connection = source.connect(observer)
  const id = world.snapshot().sessions[0].id
  await connection.select(id)
  const latest = await source.historyReader.turns(id, { kind: 'latest' })
  /** @type {HistoryWindow} */
  const before = { kind: 'before', cursor: latest.beforeCursor }
  const pending = source.historyReader.turns(id, before)
  world.clock.advance(0)
  let settled = false
  void pending.then(
    () => {
      settled = true
    },
    () => {
      settled = true
    }
  )
  await Promise.resolve()
  assert.equal(settled, false, 'a zero-time advance is not a reset')
  world.clock.reset()
  await assert.rejects(pending, /interrupted/)
  const retry = source.historyReader.turns(id, before)
  world.clock.advance(500)
  assert.equal((await retry).entries.length, 1)
  connection.close()
  world.close()
})

test('closing the world settles an in-flight older read without advancing the clock', async () => {
  const world = new MockWorld(177, 'ready', 'm1')
  const source = createMockSessionSource(world)
  const id = world.snapshot().sessions[0].id
  const latest = await source.historyReader.turns(id, { kind: 'latest' })
  const pending = source.historyReader.turns(id, { kind: 'before', cursor: latest.beforeCursor })
  world.close()
  await assert.rejects(pending, /interrupted/)
})
