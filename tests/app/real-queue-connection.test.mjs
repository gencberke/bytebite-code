import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { partialWire } from './wire-fixture.ts'

// Exercise the real connection and controller with only the Tauri transport replaced.
const sourceRoot = new URL('../../apps/desktop/src/', import.meta.url)
const core = `
export class Channel {
  constructor(callback) { globalThis.queueConnectionTransport.channel = callback }
}
export function invoke(name, args) { return globalThis.queueConnectionTransport.invoke(name, args) }
`
const coreUrl = `data:text/javascript,${encodeURIComponent(core)}`
const hooks = registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === '@tauri-apps/api/core') return { url: coreUrl, shortCircuit: true }
    if (specifier.startsWith('@/')) return nextResolve(new URL(`${specifier.slice(2)}.ts`, sourceRoot).href, context)
    if (
      context.parentURL?.startsWith(sourceRoot.href) &&
      /^\.\.?\//.test(specifier) &&
      !/\.[cm]?[jt]sx?$/.test(specifier)
    )
      return nextResolve(`${specifier}.ts`, context)
    return nextResolve(specifier, context)
  }
})
const { createRealSessionSource } = await import('../../apps/desktop/src/real-source/session-source.ts')
const { SessionController } = await import('../../apps/desktop/src/app/session-controller.ts')
hooks.deregister()
/** @import { CommandReceipt, ConnectionEvent, ModelSelection, SessionSummary, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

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
    sessions: [summary],
    storage: null,
    runtimeRecoveryError: null,
    setup: { workspace: '/workspace' },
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
  const commands = []
  const transport = {
    /** @type {(event: ConnectionEvent) => void} */
    channel: undefined,
    /** @type {(name: string, args: any) => Promise<Snapshot | CommandReceipt>} */
    invoke: async (name, args) => {
      if (name === 'connect') return snapshot
      if (name === 'dispatch') {
        commands.push(args.command)
        /** @type {CommandReceipt} */
        const receipt = {
          commandId: args.command.commandId,
          accepted: true,
          sessionId: null,
          turnId: null,
          projectId: null,
          error: null
        }
        return receipt
      }
      throw new Error(`Unexpected ${name}`)
    }
  }
  globalThis.queueConnectionTransport = transport
  const source = createRealSessionSource()
  const controller = new SessionController(source, { chooseWorkspace: async () => null })
  try {
    await setImmediate()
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
    assert.ok(observed.some(([count]) => count === 1))
    assert.ok(observed.every(([summaryCount, controlCount]) => summaryCount === controlCount))
    assert.equal(controller.read().workControl.sessions.s1.queue[0].options.runtimeMode, 'opaque/mode')
    assert.equal(controller.read().workControl.sessions.s1.paused, true)

    transport.channel({ kind: 'update', event: { sequence: 3, update: { kind: 'sessionRemoved', sessionId: 's1' } } })
    assert.equal(controller.read().snapshot.sessions.length, 0)
    assert.equal(controller.read().workControl.sessions.s1, undefined)
    const count = observed.length
    const dispatched = commands.length
    controller.close()
    transport.channel({ kind: 'update', event: { sequence: 4, update: { kind: 'sessionChanged', session: queued } } })
    assert.equal(observed.length, count)
    assert.equal((await source.workControl.enqueue('s1', 'After close', 'after')).accepted, false)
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
    delete globalThis.queueConnectionTransport
  }
})
