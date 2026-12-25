import assert from 'node:assert/strict'
import test from 'node:test'
import {
  connectTransport,
  disconnectTransport,
  importRealSource,
  ScriptedEngine,
  settle
} from './scripted-engine-connection.ts'
import { partialWire } from './wire-fixture.ts'

const { connectEngine } = await importRealSource(
  () => import('../../apps/desktop/src/real-source/engine-connection.ts')
)

test('append batches replay across the initial snapshot and stop at the first gap', async () => {
  const engine = new ScriptedEngine()
  const held = engine.hold('connect')
  connectTransport(engine)
  const sequences = []
  const snapshots = []
  let resyncs = 0
  const errors = []
  const connection = connectEngine(
    (snapshot) => snapshots.push(snapshot.sequence),
    (event) => sequences.push(event.sequence),
    () => resyncs++,
    (error) => errors.push(error)
  )
  /** @type {(sequence: number) => import('../../apps/desktop/src/generated/contracts.ts').EngineEvent} */
  const append = (sequence) => partialWire({ sequence, update: { kind: 'contentAppended' } })
  try {
    const original = engine.channel
    assert.ok(original)
    original({ kind: 'appendBatch', event: [1, 2, 3].map(append) })
    held.release()
    await settle()
    assert.deepEqual(sequences, [2, 3])
    original({ kind: 'appendBatch', event: [4, 5].map(append) })
    engine.snapshot = { ...engine.snapshot, sequence: 10 }
    original({ kind: 'appendBatch', event: [6, 8, 9].map(append) })
    original({ kind: 'update', event: append(7) })
    await settle()
    engine.channel?.({ kind: 'update', event: append(11) })
    assert.deepEqual(snapshots, [1, 10])
    assert.deepEqual(sequences, [2, 3, 4, 5, 6, 11])
    assert.equal(resyncs, 1)
    assert.deepEqual(errors, [])
  } finally {
    connection.close()
    disconnectTransport()
  }
})

test('workspace consumers follow membership and folder changes independently of title updates', async () => {
  const engine = new ScriptedEngine()
  connectTransport(engine)
  const snapshots = []
  const connection = connectEngine(
    (snapshot, _, changed) => snapshots.push([snapshot.sessions[0]?.title, changed]),
    () => {},
    assert.fail,
    assert.fail
  )
  try {
    await settle()
    for (const [title, workspace] of [
      ['First', '/a'],
      ['Renamed', '/a'],
      ['Moved', '/b']
    ])
      engine.emit(partialWire({ kind: 'sessionChanged', session: { id: 's', workspace, title } }))
    engine.emit(partialWire({ kind: 'sessionArchived', sessionId: 's' }))
    assert.deepEqual(snapshots, [
      [undefined, true],
      ['First', true],
      ['Renamed', false],
      ['Moved', true],
      [undefined, true]
    ])
  } finally {
    connection.close()
    disconnectTransport()
  }
})
