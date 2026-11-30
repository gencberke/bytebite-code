import assert from 'node:assert/strict'
import { test } from 'node:test'
import { providerEntry, providerVersionLabel } from '../../apps/desktop/src/screens/provider-mapping.ts'
import { applicationSettingsView } from '../../apps/desktop/src/screens/settings-mapping.ts'
import { RealProviders } from '../../apps/desktop/src/real-source/provider-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { SettingsValues } from '../../apps/desktop/src/app-source/settings-source.ts' */
/** @import { ModelInfo, ProviderAvailability, ProviderCheck, ProviderCompatibility, ProviderProfile, ProviderUpdate, DraftState, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {ModelInfo} */
const model = { id: 'luna', label: 'Luna', efforts: ['medium'], defaultEffort: 'medium', isDefault: true }
/** @type {ProviderAvailability} */
const availability = {
  executable: '/fixture/codex',
  version: '0.167.0',
  compatibility: { status: 'supported' },
  models: [model]
}
/** @type {ProviderCheck} */
const check = {
  providerInstance: 'default',
  provider: 'Codex',
  checkRequired: true,
  checking: false,
  availability,
  error: null,
  lastSuccessfulCatalog: { version: availability.version, models: [model] },
  capabilities: partialWire({ questions: false, steering: false }),
  workModeCatalog: null
}
/** @type {(patch?: Partial<ProviderCheck>, draft?: Partial<DraftState>) => Snapshot} */
const snapshot = (patch = {}, draft = {}) =>
  partialWire({ providerChecks: [{ ...check, ...patch }], providerProfiles: [], restartContinuations: [], draft })

test('registered providers select through the engine and only snapshots change the selected draft', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return partialWire({ accepted: true })
  })
  /** @type {Snapshot} */
  const data = partialWire({
    providerChecks: [check, { ...check, providerInstance: 'claude', provider: 'Claude' }],
    providerProfiles: [],
    restartContinuations: [],
    draft: { providerInstance: 'default' }
  })
  source.update(data)
  assert.equal(source.read().instances.length, 2)
  await source.select('claude', 'choose')
  assert.deepEqual(sent, [{ kind: 'selectProvider', providerInstance: 'claude', commandId: 'choose' }])
  assert.equal(source.read().selectedId, 'default')
  source.update({ ...data, draft: partialWire({ providerInstance: 'claude' }) })
  assert.equal(source.read().selectedId, 'claude')
  assert.equal(source.defaultSelection('claude').provider, 'Claude')
  assert.equal((await source.select('missing', 'unknown')).accepted, false)
  assert.equal(sent.length, 1)
})

test('older releases can work and a broken version is scoped to its provider', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  /** @type {ProviderCompatibility} */
  const older = { status: 'unsupported', message: 'Install Codex 0.167.0 or newer.' }
  /** @type {ProviderCompatibility} */
  const broken = { status: 'broken', message: 'Install Claude Code 2.1.311 or newer.' }
  source.update(
    partialWire({
      providerChecks: [
        { ...check, availability: { ...availability, version: '0.166.0', compatibility: older } },
        {
          ...check,
          providerInstance: 'claude',
          provider: 'Claude',
          availability: { ...availability, models: [], compatibility: broken }
        }
      ],
      providerProfiles: [],
      restartContinuations: [],
      draft: { providerInstance: 'default', error: 'Invalid workspace' }
    })
  )
  const codex = source.read().instances.find(({ id }) => id === 'default')
  const claude = source.read().instances.find(({ id }) => id === 'claude')
  assert.equal(codex.status, 'unsupported')
  assert.equal(codex.reason, older.message)
  assert.equal(source.unavailableReason('default'), undefined)
  assert.equal(source.defaultSelection('default').model, model.id)
  assert.equal(claude.status, 'incompatible')
  assert.equal(source.unavailableReason('claude'), broken.message)
  assert.equal(source.defaultSelection('claude'), undefined)
})

test('real provider cache stays visible but never supplies a usable stale selection', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  source.update(snapshot())
  assert.deepEqual(source.defaultSelection('default'), { provider: 'Codex', model: 'luna', effort: 'medium' })
  source.update(snapshot({ checking: true, availability: null }))
  assert.equal(source.read().instances[0].catalogStale, true)
  assert.deepEqual(source.read().instances[0].models, [model])
  assert.equal(source.defaultSelection('default'), undefined)
  source.update(snapshot({ availability: null, error: 'Catalog refresh failed' }))
  assert.equal(
    source.selectionReason('default', { provider: 'Codex', model: 'luna', effort: 'medium' }),
    'Catalog refresh failed'
  )
  assert.equal(source.read().instances[0].status, 'failed')
  source.update(
    snapshot({
      availability: { ...availability, models: [] },
      lastSuccessfulCatalog: { version: availability.version, models: [] }
    })
  )
  assert.deepEqual(source.read().instances[0].models, [])
  assert.equal(source.read().instances[0].catalogStale, false)
  assert.equal(source.defaultSelection('default'), undefined)
})

test('the real source retries through the engine and rejects operations after close', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return partialWire({ accepted: true })
  })
  source.update(snapshot())
  assert.deepEqual(source.read().instances[0].capabilities, { questions: false, steer: false, plan: false })
  assert.equal(source.namedProfiles, true)
  assert.equal((await source.recheck('unknown', 'bad')).accepted, false)
  assert.equal((await source.recheck('default', 'retry')).accepted, true)
  source.close()
  assert.equal((await source.recheck('default', 'closed')).accepted, false)
  assert.deepEqual(sent, [{ kind: 'recheckProvider', providerInstance: 'default', commandId: 'retry' }])
})

test('only a recognized Codex release display drops its CLI prefix', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  const reported = 'codex-cli 0.167.0'
  source.update(snapshot({ availability: { ...availability, version: reported } }))
  const instance = source.read().instances[0]
  assert.equal(instance.version, reported)
  assert.equal(providerEntry(instance, []).version, '0.167.0')
  assert.equal(providerVersionLabel('Codex', '0.167.0'), '0.167.0')
  assert.equal(providerVersionLabel('Codex', 'codex-cli dev build'), 'codex-cli dev build')
  assert.equal(providerVersionLabel('Codex', 'codex-cli 0.168.0-beta.1'), 'codex-cli 0.168.0-beta.1')
  assert.equal(providerVersionLabel('Claude', '2.1.311 (Claude Code)'), '2.1.311 (Claude Code)')
})

test('a saved title choice shows its provider isolation reason while conversation work stays available', () => {
  const providers = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  const reason = 'Codex keeps an MCP server enabled outside the user configuration. Choose another title model.'
  providers.update(snapshot({ availability: { ...availability, titleUnavailableReason: reason } }))
  /** @type {SettingsValues} */
  const draft = partialWire({ titleModel: { providerInstance: 'default', model: model.id, effort: 'medium' } })
  const view = applicationSettingsView(partialWire({ draft, status: 'saved' }), providers.read())
  assert.equal(view.title.notice, `${reason} New Sessions use their first message as a title.`)
  assert.equal(providers.unavailableReason('default'), undefined)
  assert.equal(providers.defaultSelection('default').model, model.id)
})

test('update notices follow the latest engine snapshot without changing the provider selection', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  const selected = { providerInstance: 'default' }
  const data = snapshot({}, selected)
  /** @type {ProviderUpdate} */
  const update = {
    providerInstance: 'default',
    state: 'available',
    currentVersion: '0.167.0',
    latestVersion: '0.170.0'
  }
  source.update({ ...data, providerUpdates: { checksEnabled: true, entries: [update], manualCommands: [] } })
  assert.deepEqual(source.read().updates.entries, [update])
  assert.equal(source.read().selectedId, selected.providerInstance)
  assert.equal(source.defaultSelection('default').model, model.id)
  source.update({ ...data, providerUpdates: { checksEnabled: false, entries: [], manualCommands: [] } })
  assert.deepEqual(source.read().updates, { checksEnabled: false, entries: [], manualCommands: [] })
})

test('provider projection keeps its own subscription stable through unrelated summaries', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  const initial = snapshot({}, { providerInstance: 'default' })
  source.update(initial)
  const ready = source.read()
  let changes = 0
  source.subscribe(() => changes++)
  source.update({ ...initial, sequence: 2, sessions: [] })
  assert.equal(source.read(), ready)
  assert.equal(changes, 0)
  const updates = { checksEnabled: true, entries: [], manualCommands: [] }
  source.updateMaintenance(updates)
  assert.equal(source.read().instances, ready.instances)
  assert.equal(source.read().updates, updates)
  source.update({ ...initial, providerUpdates: updates, sequence: 3 })
  assert.equal(changes, 1)
})

test('provider rows stay in the same order when checks complete in different orders', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  /** @type {ProviderCheck} */
  const claude = { ...check, providerInstance: 'claude', provider: 'Claude' }
  const initial = { ...snapshot(), providerChecks: [claude, check] }
  source.update(initial)
  const orderedIds = source.read().instances.map(({ id }) => id)

  source.update({ ...initial, providerChecks: [check, { ...claude, checking: true }] })
  assert.deepEqual(
    source.read().instances.map(({ id }) => id),
    orderedIds
  )
  assert.equal(source.read().instances.find(({ id }) => id === 'claude').status, 'checking')
})

test('named profile edits use the dialog revision and never save the discovered path as an override', async () => {
  const commands = []
  const source = new RealProviders(async (command) => {
    commands.push(command)
    return partialWire({ accepted: !('expectedRevision' in command) || command.expectedRevision === 'revision-2' })
  })
  /** @type {ProviderProfile} */
  const profile = {
    id: 'profile-a',
    revision: 'revision-1',
    providerInstance: 'work-a',
    driver: 'codex',
    displayName: 'Work',
    configHome: '/fixture/work',
    executablePath: null
  }
  const namedCheck = { ...check, providerInstance: profile.providerInstance }
  source.update({ ...snapshot(), providerProfiles: [profile] })
  assert.deepEqual(
    source.read().instances.map(({ id, name, status }) => ({ id, name, status })),
    [
      { id: 'default', name: 'Default', status: 'ready' },
      { id: 'work-a', name: 'Work', status: 'unchecked' }
    ]
  )
  const data = { ...snapshot(), providerChecks: [check, namedCheck] }
  source.update({ ...data, providerProfiles: [profile] })
  const dialogTarget = source.read().instances.find((row) => row.id === 'work-a').profile
  source.update({ ...data, providerProfiles: [{ ...profile, revision: 'revision-2', displayName: 'Other edit' }] })
  assert.equal((await source.edit('work-a', { name: 'My edit' }, 'stale', dialogTarget)).accepted, false)
  assert.equal(commands[0].expectedRevision, 'revision-1')
  assert.equal(commands[0].profileId, 'profile-a')
  assert.equal(commands[0].config.executablePath, null)
  assert.equal(source.read().instances[1].name, 'Other edit')
  await source.remove('work-a', 'remove', { id: 'profile-a', revision: 'revision-2' })
  assert.deepEqual(commands.at(-1), {
    kind: 'removeProviderProfile',
    commandId: 'remove',
    profileId: 'profile-a',
    expectedRevision: 'revision-2'
  })
  assert.equal((await source.remove('default', 'built-in', dialogTarget)).accepted, false)
  assert.equal(commands.length, 2)
  await source.create({ provider: 'Claude', name: 'Other', configDirectory: '/fixture/claude', command: '' }, 'add')
  assert.deepEqual(commands.at(-1), {
    kind: 'addProviderProfile',
    commandId: 'add',
    config: { driver: 'claude', displayName: 'Other', configHome: '/fixture/claude', executablePath: null }
  })
})

test('known auth and executable failures retain the stale catalog and retry only the requested instance', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return partialWire({ accepted: true })
  })
  const auth = 'Claude Code is not signed in; sign in from Settings → Providers and retry'
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        { ...check, availability: null, error: 'Codex is not available in PATH or supported install locations.' },
        { ...check, provider: 'Claude', providerInstance: 'claude', availability: null, error: auth }
      ]
    })
  )
  const codex = source.read().instances.find(({ id }) => id === 'default')
  const claude = source.read().instances.find(({ id }) => id === 'claude')
  assert.equal(codex.status, 'missing')
  assert.equal(claude.status, 'signed-out')
  assert.equal(claude.reason, auth)
  assert.deepEqual(claude.models, [model])
  assert.equal(claude.catalogStale, true)
  assert.equal(source.defaultSelection('claude'), undefined)
  await source.recheck('claude', 'retry')
  assert.deepEqual(sent, [{ kind: 'recheckProvider', commandId: 'retry', providerInstance: 'claude' }])
})

test('Claude Code missing from its search or its configured path shows as missing', () => {
  const source = new RealProviders(async () => partialWire({ accepted: true }))
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude',
          availability: null,
          error:
            'Claude Code is not available in PATH or supported install locations. Install Claude Code and retry setup. Searched: /usr/local/bin.'
        },
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude-work',
          availability: null,
          error:
            'Claude Code is not available at /opt/claude/bin/claude. Install Claude Code or correct the executable path and retry setup.'
        }
      ]
    })
  )
  assert.deepEqual(
    source.read().instances.map((instance) => instance.status),
    ['missing', 'missing']
  )
})

test('a sign-in shows on its instance and its commands target that instance (GEN-223)', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return partialWire({ accepted: true })
  })
  const signIn = { running: true, url: 'https://auth.example.test/authorize', error: null }
  source.update(snapshot({ availability: null, error: 'Codex is not signed in.', signIn }))
  const [instance] = source.read().instances
  assert.equal(instance.status, 'signed-out')
  assert.deepEqual(instance.signIn, signIn)
  assert.deepEqual(providerEntry(instance, []).signIn, signIn)
  await source.signIn('default', 'me@example.test', 'start')
  await source.cancelSignIn('default', 'stop')
  assert.deepEqual(sent, [
    { kind: 'signInProvider', commandId: 'start', providerInstance: 'default', email: 'me@example.test' },
    { kind: 'cancelProviderSignIn', commandId: 'stop', providerInstance: 'default' }
  ])
  assert.equal((await source.signIn('missing', null, 'unknown')).accepted, false)
  assert.equal(sent.length, 2)
})

test('Antigravity maps its agy command fallback and provider mark', () => {
  const source = new RealProviders(async () => partialWire({ accepted: true }))
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        {
          ...check,
          provider: 'Antigravity',
          providerInstance: 'antigravity',
          availability: null,
          error: 'Antigravity is not available in PATH or supported install locations.'
        }
      ]
    })
  )
  const [instance] = source.read().instances
  assert.equal(instance.status, 'missing')
  assert.equal(instance.command, 'agy')
  assert.deepEqual(providerEntry(instance, []).mark, { name: 'Antigravity', mark: 'antigravity' })
})
