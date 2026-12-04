import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { partialWire } from './wire-fixture.ts'
import {
  ScriptedEngine,
  connectTransport,
  disconnectTransport,
  importRealSource
} from './scripted-engine-connection.ts'

// Exercise the real connection and controller with only the Tauri transport replaced.
const { createRealSessionSource, SessionController } = await importRealSource(async () => ({
  ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
  ...(await import('../../apps/desktop/src/app/session-controller.ts'))
}))
/** @import { ModelSelection, SessionSummary, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

/** The receipt of a command the source refused locally, which dispatched nothing. */
const refusal = (
  /** @type {import('../../apps/desktop/src/app-source/work-control-source.ts').BuiltCommand} */ built
) => ('refused' in built ? built.refused : undefined)

test('connection publishes each queue with its corresponding Session snapshot and fences close', async () => {
  /** @type {ModelSelection} */
  const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
  /** @type {SessionSummary} */
  const summary = partialWire({
    id: 's1',
    provider: 'Codex',
    providerInstance: 'default',
    latestModelSelection: selection,
    queue: { entries: [], paused: false, pauseReason: null }
  })
  /** @type {Snapshot} */
  const snapshot = partialWire({
    sequence: 1,
    projects: [],
    sessions: [summary, { ...summary, id: 's2' }],
    storage: null,
    runtimeRecoveryError: null,
    providerProfiles: [],
    restartContinuations: [],
    draft: { workspace: '/workspace' },
    providerChecks: [
      {
        providerInstance: 'default',
        provider: 'Codex',
        checking: false,
        error: null,
        capabilities: { questions: false, steering: false },
        availability: {
          executable: 'codex',
          version: '1',
          compatibility: { status: 'supported' },
          models: [{ id: 'model-a', label: 'A', efforts: ['high'], defaultEffort: 'high', isDefault: true }]
        },
        lastSuccessfulCatalog: null
      }
    ]
  })
  const transport = new ScriptedEngine(snapshot)
  const commands = transport.dispatched
  connectTransport(transport)
  const source = createRealSessionSource()
  const controller = new SessionController(source, { chooseWorkspace: async () => null })
  try {
    await setImmediate()
    const unchanged = source.workControl.read().sessions.s2
    const observed = []
    controller.subscribe(() => {
      const state = controller.read()
      const row = state.snapshot?.sessions.find((session) => session.id === 's1')
      const control = state.workControl?.sessions.s1
      observed.push([row?.queue.entries.length, control?.queue.length])
    })
    /** @type {SessionSummary} */
    const queued = {
      ...summary,
      queue: {
        entries: [{ id: 'q1', text: 'Queued', modelSelection: selection, runtimeMode: 'opaque/mode', workModes: null }],
        paused: true,
        pauseReason: 'Stopped'
      }
    }
    transport.channel({ kind: 'update', event: { sequence: 2, update: { kind: 'sessionChanged', session: queued } } })
    assert.deepEqual(observed, [[1, 1]], 'publish the matching queue and summary together once')
    assert.equal(source.workControl.read().sessions.s2, unchanged, 'unrelated work controls keep their identity')
    assert.equal(controller.read().workControl.sessions.s1.queue[0].options.runtimeMode, 'opaque/mode')
    assert.equal(controller.read().workControl.sessions.s1.paused, true)

    transport.channel({ kind: 'update', event: { sequence: 3, update: { kind: 'sessionRemoved', sessionId: 's1' } } })
    assert.deepEqual(
      controller.read().snapshot.sessions.map(({ id }) => id),
      ['s2']
    )
    assert.equal(controller.read().workControl.sessions.s1, undefined)
    const count = observed.length
    const dispatched = commands.length
    controller.close()
    transport.channel({ kind: 'update', event: { sequence: 4, update: { kind: 'sessionChanged', session: queued } } })
    assert.equal(observed.length, count)
    assert.equal(refusal(source.workControl.queueCommand('s1', 'After close', 'after'))?.accepted, false)
    assert.equal(
      (await source.submit({ kind: 'sendMessage', commandId: 'late', sessionId: 's1', text: 'After close' })).accepted,
      false
    )
    await controller.connection.select('s1')
    // An empty observer: a closed source must refuse before it uses one.
    assert.throws(() => source.connect(partialWire({})), /closed/i)
    assert.equal(commands.length, dispatched)
  } finally {
    controller.close()
    disconnectTransport()
  }
})
