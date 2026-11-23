import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, settle } from './scripted-engine-connection.ts'

// Send while the composer has to wait, through the real controller and source
// over a scripted engine.

const sends = (/** @type {ScriptedEngine} */ engine) =>
  engine.dispatched.filter((command) => command.kind === 'sendMessage')

test('a settled Turn still cleaning up shows a wait, keeps the draft and sends once released', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { status: 'interrupted' })
  engine.controls.set('s1', { runtimePresent: true })
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    assert.equal(f.controller.read().control.latestTurn.status, 'interrupted')
    // Not a working Turn: Send is named as waiting rather than offered and then ignored.
    assert.deepEqual(f.controller.block, { kind: 'turn-finishing' })
    f.controller.setDraft('Are you there')
    await f.controller.send('send')
    assert.equal(sends(engine).length, 0)
    assert.equal(f.controller.composer.status().error, undefined)
    assert.equal(f.controller.composer.readDraft(), 'Are you there')

    engine.controls.set('s1', { runtimePresent: false })
    engine.emit({ kind: 'sessionControlChanged', sessionId: 's1', runtimePresent: false })
    await settle()
    assert.equal(f.controller.block, undefined)
    await f.controller.send('send')
    assert.deepEqual(
      sends(engine).map((command) => command.text),
      ['Are you there']
    )
  } finally {
    f.close()
  }
})

test('a Send waiting for its receipt is pending at once and keeps the draft until accepted', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1')
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    f.controller.setDraft('Run the checks')
    // The engine answers only after its version probe; hold that receipt.
    const held = engine.hold((call) => call.name === 'dispatch' && call.args.command.kind === 'sendMessage')
    const sending = f.controller.send('send')
    assert.deepEqual(f.controller.block, { kind: 'sending' })
    assert.equal(f.controller.composer.readDraft(), 'Run the checks')
    // A repeated Enter while pending starts nothing more.
    await f.controller.send('send')
    held.release()
    await sending
    await settle()
    assert.equal(sends(engine).length, 1)
    // Accepted: the new Turn works; the pending state is gone.
    assert.deepEqual(f.controller.block, { kind: 'turn-working' })
    assert.equal(f.controller.composer.readDraft(), '')
  } finally {
    f.close()
  }
})
