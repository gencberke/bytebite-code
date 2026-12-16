import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectTransport, disconnectTransport, importRealSource } from './scripted-engine-connection.ts'

// GEN-146: the real controller, provider source and update requests; only the Tauri
// transport is replaced by a small engine that, like the real one, accepts a request for a
// provider that is already updating as covered and refuses to dismiss a result it no longer has.
const { createRealSessionSource, SessionController, ProviderUpdateRequests, providerEntry, providerUpdatesView } =
  await importRealSource(async () => ({
    ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
    ...(await import('../../apps/desktop/src/app/session-controller.ts')),
    ...(await import('../../apps/desktop/src/app/provider-update-requests.ts')),
    ...(await import('../../apps/desktop/src/screens/provider-mapping.ts'))
  }))
const { partialWire } = await import('./wire-fixture.ts')
/** @import { Command, CommandReceipt, ProviderCheck, ProviderUpdate, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {(providerInstance: string, provider: string) => ProviderCheck} */
const check = (providerInstance, provider) =>
  partialWire({
    providerInstance,
    provider,
    checking: false,
    error: null,
    capabilities: { questions: false, steering: true },
    availability: { executable: provider, version: '1', compatibility: { status: 'supported' }, models: [] },
    lastSuccessfulCatalog: null
  })
/** @type {(providerInstance: string, state: ProviderUpdate['state'], patch?: Partial<ProviderUpdate>) => ProviderUpdate} */
const update = (providerInstance, state, patch = {}) => ({
  providerInstance,
  state,
  currentVersion: '1.0.0',
  latestVersion: '2.0.0',
  ...patch
})

/** @param {ProviderUpdate[]} entries */
function startEngine(entries) {
  const engine = {
    channel: undefined,
    /** @type {Snapshot} */
    snapshot: partialWire({
      sequence: 1,
      projects: [],
      sessions: [],
      storage: null,
      runtimeRecoveryError: null,
      providerProfiles: [],
      restartContinuations: [],
      draft: null,
      providerChecks: [check('codex-a', 'Codex'), check('codex-b', 'Codex'), check('claude', 'Claude')],
      providerUpdates: { checksEnabled: true, entries, manualCommands: [] }
    }),
    /** @type {Command[]} */
    dispatched: [],
    /** Receipts wait for this while set, so a test can act while a request is pending. */
    /** @type {Promise<void> | undefined} */
    hold: undefined,
    /**
     * @param {ProviderUpdate[]} next
     * @param {Snapshot['providerUpdates']['checkState']} [checkState]
     */
    publish(next, checkState) {
      engine.snapshot = {
        ...engine.snapshot,
        sequence: engine.snapshot.sequence + 1,
        providerUpdates: { checksEnabled: true, entries: next, manualCommands: [], checkState }
      }
      engine.channel({
        kind: 'update',
        event: {
          sequence: engine.snapshot.sequence,
          update: { kind: 'providerUpdatesChanged', updates: engine.snapshot.providerUpdates }
        }
      })
    },
    /** @returns {CommandReceipt} */
    decide(command) {
      /** @type {CommandReceipt} */
      const receipt = {
        commandId: command.commandId,
        accepted: true,
        sessionId: null,
        turnId: null,
        projectId: null,
        error: null
      }
      const current = engine.snapshot.providerUpdates.entries
      if (command.kind === 'dismissProviderUpdate') {
        const found = current.find((entry) => entry.providerInstance === command.providerInstance)
        if (!found || !['updated', 'failed', 'outdated'].includes(found.state))
          return { ...receipt, accepted: false, error: 'No provider update result to dismiss.' }
        // Dismissing never hides a release the installation still lacks.
        engine.publish(
          current.flatMap((entry) =>
            entry !== found ? [entry] : entry.state === 'outdated' ? [{ ...entry, state: 'available' }] : []
          )
        )
      }
      return receipt
    },
    async invoke(name, args) {
      if (name === 'connect') return engine.snapshot
      if (name !== 'dispatch') throw new Error(`Unexpected ${name}`)
      engine.dispatched.push(args.command)
      await engine.hold
      return engine.decide(args.command)
    }
  }
  connectTransport(engine)
  return engine
}

/** @param {ProviderUpdate[]} entries */
async function open(entries) {
  const engine = startEngine(entries)
  const source = createRealSessionSource()
  const controller = new SessionController(source, { chooseWorkspace: async () => null })
  await setImmediate()
  const providers = source.providers
  assert.ok(providers)
  const requests = new ProviderUpdateRequests(controller.action, controller.commandId, () => providers.read())
  return {
    engine,
    controller,
    providers,
    requests,
    close() {
      controller.close()
      disconnectTransport()
    }
  }
}

const updates = (engine) => engine.dispatched.filter((command) => command.kind === 'updateProviders')

test('Refresh sends one release check through admission and completion, then permits another after failure', async () => {
  const { engine, providers, requests, close } = await open([])
  try {
    const view = () => providerUpdatesView(providers.read(), requests.refreshPending())
    const beforeRefresh = engine.dispatched.length
    let release = () => {}
    engine.hold = new Promise((resolve) => (release = resolve))
    const first = requests.refresh()
    assert.equal(view().checkState, 'checking')
    assert.equal(requests.updatePending(), false)
    assert.equal(await requests.refresh(), false)
    assert.equal(await requests.update(null), false)
    engine.publish([update('codex-a', 'available')], 'checking')
    release()
    assert.equal(await first, true)
    assert.equal(await requests.refresh(), false, 'the receipt alone does not end the check')
    assert.equal(await requests.update(null), false, 'partial release results cannot authorize a bulk update')
    engine.publish([], 'unavailable')
    assert.equal(view().checkState, 'unavailable')
    assert.equal(await requests.refresh(), true)
    engine.publish([update('codex-a', 'available')], 'current')
    assert.equal(view().entries[0]?.latestVersion, '2.0.0')
    assert.equal(view().checkState, 'current')
    engine.publish([update('codex-a', 'updating')])
    assert.equal(await requests.refresh(), false, 'an installer is running')
    assert.deepEqual(
      engine.dispatched.slice(beforeRefresh).map((command) => command.kind),
      ['refreshProviderUpdates', 'refreshProviderUpdates']
    )
  } finally {
    close()
  }
})

test('Try again with two failed instances of one provider sends one request per provider and shows no refusal', async () => {
  const { engine, controller, requests, close } = await open([
    update('codex-a', 'failed'),
    update('codex-b', 'failed'),
    update('claude', 'failed')
  ])
  try {
    assert.equal(await requests.retry(), true)
    assert.deepEqual(
      updates(engine).map((command) => command.providerInstance),
      ['codex-a', 'claude']
    )
    assert.equal(controller.actionError, undefined)
  } finally {
    close()
  }
})

test('Try again runs a still-outdated update whose installer ByteBite Code runs, not a manual one', async () => {
  const { engine, requests, close } = await open([
    update('codex-a', 'outdated', { fallbackCommand: 'brew upgrade --cask codex' }),
    update('claude', 'outdated', { manualCommand: 'npm install -g @anthropic-ai/claude-code' })
  ])
  try {
    await requests.retry()
    assert.deepEqual(
      updates(engine).map((command) => command.providerInstance),
      ['codex-a']
    )
  } finally {
    close()
  }
})

test('an update waiting for its receipt sends nothing more for its provider, from the status bar or Settings', async () => {
  const { engine, controller, providers, requests, close } = await open([
    update('codex-a', 'available'),
    update('codex-b', 'available'),
    update('claude', 'failed')
  ])
  try {
    let release = () => {}
    engine.hold = new Promise((resolve) => (release = resolve))
    const first = requests.update('codex-a')
    // A second click, the other Codex instance in Settings, and Update all all wait for the receipt.
    const repeats = [requests.update('codex-a'), requests.update('codex-b'), requests.update(null)]
    await setImmediate()
    assert.equal(updates(engine).length, 1, 'only the first request reaches the engine while it is pending')
    assert.equal(requests.updatePending('codex-b'), true)
    assert.equal(requests.updatePending('claude'), false)
    assert.equal(
      providerEntry(providers.read().instances[1], [], providers.read().updates, requests.updatePending('codex-b'))
        .update?.pending,
      true
    )
    // Another provider's retry is not held back by the Codex request.
    const retry = requests.retry()
    release()
    assert.equal(await first, true)
    assert.deepEqual(await Promise.all(repeats), [false, false, false])
    assert.equal(await retry, true)
    assert.deepEqual(
      updates(engine).map((command) => command.providerInstance),
      ['codex-a', 'claude']
    )
    assert.equal(requests.updatePending(), false)
    assert.equal(controller.actionError, undefined)
  } finally {
    close()
  }
})

test('Dismiss puts away results once, and dismissing Outdated leaves the release offered', async () => {
  const { engine, controller, providers, requests, close } = await open([
    update('codex-a', 'outdated', { fallbackCommand: 'brew upgrade --cask codex' }),
    update('claude', 'updated')
  ])
  try {
    let release = () => {}
    engine.hold = new Promise((resolve) => (release = resolve))
    const first = requests.dismiss(['failed', 'outdated'])
    assert.equal(requests.dismissPending(), true)
    const repeat = requests.dismiss(['failed', 'outdated'])
    await setImmediate()
    release()
    assert.equal(await first, true)
    assert.equal(await repeat, false)
    await requests.dismiss(['updated'])
    assert.equal(controller.actionError, undefined)
    assert.deepEqual(
      engine.dispatched.filter((command) => command.kind === 'dismissProviderUpdate').map((c) => c.providerInstance),
      ['codex-a', 'claude']
    )
    assert.deepEqual(
      providers.read().updates?.entries.map((entry) => [entry.providerInstance, entry.state]),
      [['codex-a', 'available']]
    )
  } finally {
    close()
  }
})
