import assert from 'node:assert/strict'
import { test } from 'node:test'
import { providerEntry, providerVersionLabel } from '../../apps/desktop/src/screens/provider-mapping.ts'
import { applicationSettingsView } from '../../apps/desktop/src/screens/settings-mapping.ts'
import { RealProviders } from '../../apps/desktop/src/real-source/provider-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { SettingsValues } from '../../apps/desktop/src/app-source/settings-source.ts' */
/** @import { ModelInfo, PermissionLevel, ProviderAvailability, ProviderCheck, ProviderCompatibility, ProviderProfile, ProviderUpdate, DraftState, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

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

test('an older usable CLI clears a failed login and keeps the saved title model available', () => {
  const source = new RealProviders(() => assert.fail('Reading the catalog must not dispatch a command'))
  const signIn = { running: false, url: null, error: 'Browser login failed' }
  const catalog = {
    signIn,
    catalogRevision: 'rev',
    capabilities: { ...check.capabilities, titleGeneration: true }
  }
  source.update(
    snapshot({
      ...catalog,
      availability: {
        ...availability,
        version: '0.166.0',
        compatibility: { status: 'unsupported', message: 'Install Codex 0.167.0 or newer.' }
      }
    })
  )
  const saved = { providerInstance: 'default', model: model.id, effort: 'medium' }
  const view = applicationSettingsView(partialWire({ draft: { titleModel: saved }, status: 'saved' }), source.read())
  assert.equal(source.read().instances[0].signIn, undefined)
  assert.equal(view.title.notice, undefined)
  assert.deepEqual(view.title.efforts, model.efforts)
  source.update(
    snapshot({
      ...catalog,
      availability: { ...availability, models: [], compatibility: { status: 'broken', message: 'Update required' } }
    })
  )
  assert.equal(source.read().instances[0].titleGeneration, false)
  assert.deepEqual(source.read().instances[0].signIn, signIn)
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

test('only checked title-capable accounts offer models, preserving an unavailable saved choice', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  const usable = { ...check, catalogRevision: 'rev', capabilities: { ...check.capabilities, titleGeneration: true } }
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        usable,
        { ...usable, providerInstance: 'other', provider: 'OpenCode', capabilities: check.capabilities },
        {
          ...usable,
          providerInstance: 'blocked',
          availability: { ...availability, titleUnavailableReason: 'Isolation failed' }
        },
        { ...usable, providerInstance: 'stale', checking: true, availability: null },
        { ...usable, providerInstance: 'unchecked', catalogRevision: undefined }
      ]
    })
  )
  const saved = { providerInstance: 'other', model: model.id, effort: 'medium' }
  const view = applicationSettingsView(partialWire({ draft: { titleModel: saved }, status: 'saved' }), source.read())
  assert.deepEqual(
    view.title.choices.filter((choice) => !choice.disabled).map((choice) => JSON.parse(choice.id)),
    [['default', model.id]]
  )
  const unavailable = view.title.choices.find((choice) => choice.id === view.title.selected)
  assert.equal(unavailable?.disabled, true)
  assert.equal(unavailable?.label, 'Unavailable · OpenCode · Default · luna')
  assert.deepEqual(view.title.efforts, [])
  assert.match(view.title.notice, /first message/)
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
  assert.equal(view.title.notice, `${reason} New sessions use their first message as a title.`)
  assert.equal(providers.unavailableReason('default'), undefined)
  assert.equal(providers.defaultSelection('default').model, model.id)
})

test('default permissions name the mode each provider starts in, from its own catalog (GEN-245)', () => {
  const providers = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  /** @type {(modes: [string, string, PermissionLevel][], defaultId: string) => ProviderCheck['workModeCatalog']} */
  const catalog = (modes, defaultId) =>
    partialWire({
      defaultModes: { runtimeMode: defaultId, interactionMode: 'default' },
      runtimeModes: modes.map(([id, label, level]) => partialWire({ id, label, level })),
      supportsPlan: true
    })
  providers.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        // Deliberately first in the snapshot. Settings lists OpenCode last (GEN-302).
        {
          ...check,
          provider: 'OpenCode',
          providerInstance: 'opencode',
          workModeCatalog: catalog([['manual', 'Ask', 'approval-required']], 'manual')
        },
        {
          ...check,
          workModeCatalog: catalog(
            [
              ['read-only', 'Read only', 'read-only'],
              ['manual', 'Ask', 'approval-required'],
              ['auto', 'Auto', 'auto'],
              ['full-access', 'Full access', 'full-access']
            ],
            'manual'
          )
        },
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude',
          workModeCatalog: catalog(
            [
              ['manual', 'Ask', 'approval-required'],
              ['full-access', 'Full access', 'full-access']
            ],
            'manual'
          )
        }
      ]
    })
  )
  /** @type {SettingsValues} */
  const draft = partialWire({ defaultPermission: 'approval-required' })
  const view = applicationSettingsView(partialWire({ draft, status: 'saved' }), providers.read())
  assert.equal(view.defaultPermission, 'approval-required')
  assert.deepEqual(view.permissionModes, {
    provider: 'Codex: Ask · Claude: Ask · OpenCode: Ask',
    'read-only': 'Codex: Read only · Claude: Ask · OpenCode: Ask',
    'approval-required': 'Codex: Ask · Claude: Ask · OpenCode: Ask',
    auto: 'Codex: Auto · Claude: Ask · OpenCode: Ask',
    'full-access': 'Codex: Full access · Claude: Full access · OpenCode: Ask'
  })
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
  source.update(
    snapshot({ availability: null, failure: 'failed', error: 'Codex is not signed in. Unexpected response' })
  )
  assert.equal(source.read().instances[0].status, 'failed')
  const auth = 'Please authenticate again'
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        { ...check, availability: null, failure: 'missing', error: 'Executable absent' },
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude',
          availability: null,
          failure: 'signedOut',
          error: auth
        }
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

test('a first-run draft on an unusable primary moves to the first ready provider until the user picks (GEN-245)', async () => {
  const sent = []
  const make = () =>
    new RealProviders(
      async (command) => {
        sent.push(command)
        return partialWire({ accepted: true })
      },
      { commandId: () => 'fallback' }
    )
  /** @type {ProviderCheck} */
  const signedOut = {
    ...check,
    availability: null,
    failure: 'signedOut',
    error: 'Codex is not signed in. Sign in from Settings → Providers, then retry setup.'
  }
  const claude = { ...check, provider: 'Claude', providerInstance: 'claude' }
  /** @type {(checks: ProviderCheck[], providerInstance?: string) => Snapshot} */
  const at = (checks, providerInstance = 'default') =>
    partialWire({ providerChecks: checks, providerProfiles: [], restartContinuations: [], draft: { providerInstance } })

  // Claude is ready first; the draft waits for Codex's own result, then moves once.
  let source = make()
  source.update(at([{ ...check, checking: true, availability: null }, claude]))
  assert.deepEqual(sent, [])
  source.update(at([signedOut, claude]))
  assert.deepEqual(sent, [{ kind: 'selectProvider', commandId: 'fallback', providerInstance: 'claude' }])
  source.update(at([{ ...signedOut, failure: 'signedOut', error: 'Codex is not signed in. Run codex login.' }, claude]))
  assert.equal(sent.length, 1)

  // A provider the user picked stays, even when its check fails.
  sent.length = 0
  source = make()
  source.update(at([{ ...check, checking: true, availability: null }, claude]))
  await source.select('default', 'user')
  source.update(at([signedOut, claude]))
  assert.deepEqual(sent, [{ kind: 'selectProvider', commandId: 'user', providerInstance: 'default' }])

  // An older, working login is a last resort once other checks settle.
  sent.length = 0
  source = make()
  /** @type {ProviderCheck} */
  const older = {
    ...claude,
    availability: { ...availability, compatibility: { status: 'unsupported', message: 'An update is available.' } }
  }
  const pending = { ...check, provider: 'OpenCode', providerInstance: 'opencode', checking: true, availability: null }
  source.update(at([signedOut, older, pending]))
  assert.deepEqual(sent, [])
  source.update(at([signedOut, older, { ...pending, checking: false, error: 'Not installed.' }]))
  source.update(at([signedOut, older]))
  assert.deepEqual(sent, [{ kind: 'selectProvider', commandId: 'fallback', providerInstance: 'claude' }])

  // A primary that was ready once keeps the draft when a later check fails.
  sent.length = 0
  source = make()
  source.update(at([check, claude]))
  source.update(at([signedOut, claude]))
  assert.deepEqual(sent, [])

  // A folder the draft cannot use is not the provider's failure.
  source = make()
  source.update(at([{ ...signedOut, failure: 'invalidWorkspace', error: 'Folder gone' }, claude]))
  assert.deepEqual(sent, [])
})

test("removing the draft's provider moves the draft once, to a ready provider or the first one left (GEN-352)", async () => {
  /** @type {unknown[]} */
  const sent = []
  const source = new RealProviders(
    async (command) => {
      sent.push(command)
      return partialWire({ accepted: true })
    },
    { commandId: () => 'move' }
  )
  const claude = { ...check, providerInstance: 'claude', provider: 'Claude' }
  const opencode = {
    ...check,
    providerInstance: 'opencode',
    provider: 'OpenCode',
    availability: null,
    error: 'Broken.'
  }
  /** @type {(checks: ProviderCheck[], removed?: string[]) => Snapshot} */
  const state = (providerChecks, removed = []) =>
    partialWire({
      providerChecks,
      providerProfiles: [],
      removedProviders: removed.map((providerInstance) => ({ providerInstance, provider: 'Codex' })),
      restartContinuations: [],
      draft: { providerInstance: 'default' }
    })
  source.update(state([check, claude, opencode]))
  await source.remove('default', 'remove')
  assert.deepEqual(sent, [{ kind: 'removeProvider', commandId: 'remove', providerInstance: 'default' }])
  // Nothing is ready yet and one check still runs: wait for it.
  source.update(state([{ ...claude, checking: true, availability: null }, opencode], ['default']))
  assert.equal(sent.length, 1)
  assert.deepEqual(source.read().removed, [{ id: 'default', provider: 'Codex' }])
  source.update(state([claude, opencode], ['default']))
  source.update(state([{ ...claude }, opencode], ['default']))
  assert.deepEqual(sent.slice(1), [{ kind: 'selectProvider', commandId: 'move', providerInstance: 'claude' }])

  // A working older CLI wins over a failed account even when the latter sorts first.
  source.update(state([check, claude]))
  source.update(
    state(
      [
        { ...claude, availability: null, error: 'Not installed.' },
        {
          ...opencode,
          error: null,
          availability: { ...availability, compatibility: { status: 'unsupported', message: 'Older CLI' } }
        }
      ],
      ['default']
    )
  )
  assert.deepEqual(sent.pop(), { kind: 'selectProvider', commandId: 'move', providerInstance: 'opencode' })

  // With none ready, the first one left says what it needs.
  source.update(state([check, opencode]))
  source.update(state([opencode], ['default']))
  assert.deepEqual(sent.slice(2), [{ kind: 'selectProvider', commandId: 'move', providerInstance: 'opencode' }])
  source.update(state([check, claude]))
  source.update(
    state(
      [
        claude,
        { ...check, providerInstance: 'z-codex' },
        {
          ...check,
          providerInstance: 'antigravity',
          provider: 'Antigravity'
        }
      ],
      ['default']
    )
  )
  assert.deepEqual(sent.at(-1), { kind: 'selectProvider', commandId: 'move', providerInstance: 'z-codex' })
  await source.restore('default', 'back')
  assert.deepEqual(sent.at(-1), { kind: 'restoreProvider', commandId: 'back', providerInstance: 'default' })
})

test('window focus rechecks only accounts that cannot start work, at most every ten seconds (GEN-245)', () => {
  const sent = []
  /** @type {() => void} */
  let focus = () => undefined
  let now = 1_000
  let stopped = false
  let id = 0
  const source = new RealProviders(
    async (command) => {
      sent.push(command)
      return partialWire({ accepted: true })
    },
    {
      onFocus: (listener) => {
        focus = listener
        return () => {
          stopped = true
        }
      },
      now: () => now,
      commandId: () => `focus-${++id}`
    }
  )
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        check,
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'work',
          availability: null,
          failure: 'authenticationRejected',
          error:
            'Claude Code rejected authentication for this request. Check the account in Settings → Providers or sign in again.'
        },
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude',
          availability: null,
          failure: 'signedOut',
          error: 'Claude Code is not signed in; sign in from Settings → Providers and retry'
        },
        { ...check, provider: 'Antigravity', providerInstance: 'antigravity', checking: true, availability: null }
      ]
    })
  )
  focus()
  focus()
  assert.deepEqual(sent, [{ kind: 'recheckProvider', commandId: 'focus-1', providerInstance: 'claude' }])
  const rejected = source.read().instances.find((entry) => entry.id === 'work')
  assert.ok(rejected)
  assert.equal(providerEntry(rejected, []).authenticationRejected, true)
  now += 9_999
  focus()
  assert.equal(sent.length, 1)
  now += 1
  focus()
  assert.equal(sent.length, 2)
  // An account signing in waits for its sign-in; a check would race the login (Gemini review).
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        check,
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude',
          availability: null,
          failure: 'signedOut',
          error: 'Claude Code is not signed in; sign in from Settings → Providers and retry',
          signIn: { running: true }
        }
      ]
    })
  )
  now += 60_000
  focus()
  assert.equal(sent.length, 2)
  // Once every account can start work, focus checks nothing.
  source.update(partialWire({ providerProfiles: [], providerChecks: [check] }))
  now += 60_000
  focus()
  assert.equal(sent.length, 2)
  source.close()
  assert.equal(stopped, true)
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
          failure: 'missing',
          error:
            'Claude Code is not available in PATH or supported install locations. Install Claude Code and retry setup. Searched: /usr/local/bin.'
        },
        {
          ...check,
          provider: 'Claude',
          providerInstance: 'claude-work',
          availability: null,
          failure: 'missing',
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
  source.update(snapshot({ availability: null, failure: 'signedOut', error: 'Codex is not signed in.', signIn }))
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

test('a fresh usable check supersedes a failed browser login, while a cached catalog does not', () => {
  const source = new RealProviders(() => assert.fail('No additional login or check is needed'))
  const signIn = { running: false, url: null, error: 'Browser login failed' }
  source.update(snapshot({ availability: null, failure: 'signedOut', error: 'Sign in required', signIn }))
  const account = () => source.read().instances[0]
  assert.equal(account().catalogStale, true)
  assert.deepEqual(account().signIn, signIn)
  source.update(snapshot({ signIn }))
  assert.equal(account().status, 'ready')
  assert.equal(account().signIn, undefined)
  const running = { running: true, url: 'https://example.test/login', error: null }
  source.update(snapshot({ signIn: running }))
  assert.deepEqual(account().signIn, running)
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
          failure: 'missing',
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

test('OpenCode shows as its one installed CLI with its opencode command, mark and missing checks (GEN-302)', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return partialWire({ accepted: true })
  })
  const opencode = { ...check, provider: 'OpenCode', providerInstance: 'opencode', availability: null }
  source.update(
    partialWire({
      providerProfiles: [],
      providerChecks: [
        {
          ...opencode,
          failure: 'missing',
          error:
            'OpenCode is not available in PATH or supported install locations. Install OpenCode and retry setup. Searched: /usr/local/bin, /Users/you/.opencode/bin.'
        },
        {
          ...opencode,
          providerInstance: 'opencode-path',
          failure: 'missing',
          error:
            'OpenCode is not available at /opt/opencode/bin/opencode. Install OpenCode or correct the executable path and retry setup.'
        }
      ]
    })
  )
  const instances = source.read().instances
  assert.deepEqual(
    instances.map((instance) => [instance.provider, instance.status, instance.command]),
    [
      ['OpenCode', 'missing', 'opencode'],
      ['OpenCode', 'missing', 'opencode']
    ]
  )
  assert.deepEqual(providerEntry(instances[0], []).mark, { name: 'OpenCode', mark: 'opencode' })
  // Named OpenCode accounts are not in scope (opencode-adapter.md): the engine is never asked.
  const added = await source.create({ provider: 'OpenCode', name: 'Work', command: '', configDirectory: '' }, 'add')
  assert.equal(added.error, 'OpenCode accounts cannot be added yet.')
  assert.equal(sent.length, 0)
})
