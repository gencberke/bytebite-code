import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, settle } from './scripted-engine-connection.ts'

// The real session source over a scripted engine: settings must follow the host across a renewed connection.

test('a setting the host accepts while the connection renews is on screen afterwards', async () => {
  const engine = new ScriptedEngine()
  let appearance = { mode: 'dark' }
  let reads = 0
  // The host's settings store answers with its current value and sequence.
  engine.handlers.set('read_settings', () => {
    reads++
    return {
      sequence: engine.snapshot.sequence,
      settings: [{ key: 'appearance', value: appearance }]
    }
  })
  let acceptDuringGap = false
  engine.handlers.set('connect', () => {
    if (acceptDuringGap) {
      // A Dark -> Light change was accepted after the old stream ended and before this one began;
      // its event reached neither subscription.
      acceptDuringGap = false
      appearance = { mode: 'light' }
      engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
    }
    return engine.snapshot
  })
  engine.decide = (command) => (command.kind === 'saveSetting' ? 'Settings are read-only.' : undefined)
  const app = await openRealController(engine)
  try {
    await app.source.settingsStore.load()
    assert.equal(app.source.appearance.read().committed.mode, 'dark')
    assert.equal(reads, 1, 'the startup read covers the already connected stream')

    acceptDuringGap = true
    engine.resync()
    await settle()
    assert.equal(app.source.appearance.read().committed.mode, 'light')
    assert.equal(reads, 2, 'the replacement stream reconciles the gap once')

    // A later refused change returns the screen to the host's accepted value, not the old one.
    app.source.appearance.update({ mode: 'system' })
    await settle()
    assert.equal(app.source.appearance.read().status, 'error')
    assert.equal(app.source.appearance.read().draft.mode, 'light')
  } finally {
    app.close()
  }
})
