import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, providerCheck, settle } from './scripted-engine-connection.ts'
/** @import { ProviderUpdates } from '../../apps/desktop/src/generated/contracts.ts' */

// Which provider states block the composer of a saved Session, through the real
// controller and source over a scripted engine.

test('a draft provider refusal cannot block a saved Session on another ready instance', async () => {
  const engine = new ScriptedEngine({
    providerChecks: [providerCheck('default', 'Codex'), providerCheck('claude-default', 'Claude')]
  })
  engine.addSession('s1')
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    const first = f.controller.read().control.latestTurn
    // The launch draft switches to a Claude instance whose version ByteBite Code cannot run.
    const reason = 'Claude Code 0.1.0 is incompatible with ByteBite Code.'
    const broken = providerCheck('claude-default', 'Claude')
    broken.availability.compatibility = { status: 'broken', message: reason }
    engine.emit({ kind: 'providerCheckChanged', check: broken })
    engine.emit({
      kind: 'draftChanged',
      draft: { ...engine.snapshot.draft, providerInstance: 'claude-default', provider: 'Claude', error: reason }
    })
    assert.match(f.controller.read().snapshot.draft.error, /incompatible/i)
    assert.equal(f.controller.block, undefined)
    f.controller.setDraft('Continue the original Codex Session')
    await f.controller.send()
    const { control } = f.controller.read()
    assert.equal(control.sessionId, 's1')
    assert.notEqual(control.latestTurn.id, first.id)
    assert.equal(control.latestTurn.position, first.position + 1, 'the message continued the same Session')
    assert.equal(control.latestTurn.modelProvider.preview, 'Codex')
    assert.equal(control.summary.providerInstance, 'default')
    assert.deepEqual(
      engine.dispatched.filter((command) => command.kind === 'sendMessage').map((command) => command.sessionId),
      ['s1']
    )
  } finally {
    f.close()
  }
})

test('an updating provider refuses new text without replacing a running Turn or its editable draft', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { status: 'working' })
  const f = await openRealController(engine)
  const target = { kind: /** @type {const} */ ('session'), id: 's1' }
  try {
    await f.controller.select('s1')
    await settle()
    const { control } = f.controller.read()
    assert.equal(control.latestTurn.status, 'working')

    /** @type {ProviderUpdates} */
    const updating = {
      checksEnabled: true,
      entries: [
        { providerInstance: 'default', state: 'updating', currentVersion: '0.167.0', latestVersion: '0.170.0' }
      ],
      manualCommands: []
    }
    engine.emit({ kind: 'providerUpdatesChanged', updates: updating })
    assert.deepEqual(f.controller.block, { kind: 'provider-updating', provider: 'Codex' })
    f.controller.setDraft('Keep this message')
    await f.controller.send('queue')
    assert.equal(f.controller.composer.readDraft(target), 'Keep this message')
    assert.deepEqual(
      engine.dispatched.filter((command) => command.kind === 'queueMessage'),
      []
    )
    assert.equal(f.controller.read().control.latestTurn.id, control.latestTurn.id)
    assert.equal(f.controller.read().control.latestTurn.status, 'working')

    await f.controller.stop()
    engine.changeTurn({ ...engine.latestTurn('s1'), status: 'interrupted' })
    engine.emit({ kind: 'providerUpdatesChanged', updates: { ...updating, entries: [] } })
    await f.controller.send()
    assert.equal(f.controller.composer.readDraft(target), '')
    assert.notEqual(f.controller.read().control.latestTurn.id, control.latestTurn.id)
  } finally {
    f.close()
  }
})
