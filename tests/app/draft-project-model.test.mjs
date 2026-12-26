import assert from 'node:assert/strict'
import { afterEach, beforeEach, test } from 'node:test'
import { saveProjectModel } from '../../apps/desktop/src/app/project-preferences.ts'
import { ScriptedEngine, openRealController, providerCheck, settle } from './scripted-engine-connection.ts'

// A new draft starts with the provider and model last used in its Project (GitHub #6): the real
// controller and source over a scripted engine.

const ledger = { id: 'ledger', name: 'Ledger', root: '/ledger', pinned: false, position: 0 }
const billing = { id: 'billing', name: 'Billing', root: '/billing', pinned: false, position: 1 }
const model = (/** @type {string} */ id) => ({
  id,
  label: id,
  efforts: ['high'],
  defaultEffort: 'high',
  isDefault: false
})

beforeEach(() => {
  const values = new Map()
  const localStorage = {
    getItem: (/** @type {string} */ key) => values.get(key) ?? null,
    setItem: (/** @type {string} */ key, /** @type {string} */ value) => void values.set(key, value),
    removeItem: (/** @type {string} */ key) => void values.delete(key)
  }
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { localStorage } })
})
afterEach(() => {
  Reflect.deleteProperty(globalThis, 'window')
})

/** Codex offers codex-a and codex-b, Claude offers claude-a; the draft starts on Codex without a Project. */
async function open(/** @type {(engine: ScriptedEngine) => void} */ prepare) {
  const codex = providerCheck()
  codex.availability.models = [model('codex-a'), model('codex-b')]
  const claude = providerCheck('claude', 'Claude')
  claude.availability.models = [model('claude-a')]
  const engine = new ScriptedEngine({ projects: [ledger, billing], providerChecks: [codex, claude] })
  engine.decide = (command) => {
    const draft = engine.snapshot.draft
    if (command.kind === 'selectProvider')
      engine.snapshot.draft = { ...draft, providerInstance: command.providerInstance }
    else if (command.kind === 'configure')
      engine.snapshot.draft = { ...draft, workspace: command.workspace, projectId: command.projectId }
    else return undefined
    engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
    return undefined
  }
  prepare(engine)
  const f = await openRealController(engine)
  /** Runs `action` and returns the draft's provider and the model it was configured with, if it was. */
  const configured = async (/** @type {() => Promise<void>} */ action) => {
    const before = engine.dispatched.length
    await action()
    await settle()
    const last = engine.dispatched.slice(before).findLast((command) => command.kind === 'configure')
    return last && [engine.snapshot.draft.providerInstance, last.model]
  }
  return { engine, f, configured }
}

/** A Session of `projectId` whose latest Turn started at `at`. */
const used = (
  /** @type {string} */ projectId,
  /** @type {string} */ providerInstance,
  /** @type {string} */ id,
  /** @type {number} */ at,
  patch = {}
) => ({
  summary: {
    projectId,
    providerInstance,
    latestModelSelection: { provider: providerInstance, model: id, effort: 'high' },
    latestTurnStartedAtMs: at,
    lastActivityAtMs: at,
    ...patch
  }
})

test('a new draft starts with the model last used in its Project; a project default comes first', async () => {
  const { f, configured } = await open((engine) => {
    engine.addSession('old', used('ledger', 'default', 'codex-a', 10, { lastActivityAtMs: 90 }))
    engine.addSession('new', used('ledger', 'claude', 'claude-a', 20))
    // Neither an agent's Session nor a compaction is the user's use of a model.
    engine.addSession('agent', used('ledger', 'default', 'codex-b', 30, { createdBySessionId: 'new' }))
    engine.addSession(
      'compacted',
      used('ledger', 'default', 'codex-b', 40, { latestTurnCompaction: 'onReturn', lastActivityAtMs: 5 })
    )
    engine.addSession('other', used('billing', 'default', 'codex-b', 50))
  })
  try {
    assert.deepEqual(await configured(() => f.controller.openDraft(ledger)), ['claude', 'claude-a'])
    assert.equal(
      await configured(() => f.controller.openDraft(ledger)),
      undefined,
      'reopening the same Project keeps its suggested model without reconfiguring'
    )
    assert.deepEqual(await configured(() => f.controller.openDraft(billing)), ['default', 'codex-b'])
    saveProjectModel('ledger', { instance: 'default', model: 'codex-a' })
    assert.deepEqual(await configured(() => f.controller.openDraft(ledger)), ['default', 'codex-a'])
  } finally {
    f.close()
  }
})

test('a Project without a usable last model keeps the current provider and says nothing', async () => {
  const { engine, f, configured } = await open((engine) => {
    engine.snapshot.providerChecks[1].availability = null
    engine.snapshot.providerChecks[1].error = 'Claude could not be checked.'
    engine.addSession('failed', used('billing', 'claude', 'claude-a', 10))
  })
  try {
    assert.deepEqual(await configured(() => f.controller.openDraft(ledger)), ['default', null], 'no history')
    assert.deepEqual(await configured(() => f.controller.openDraft(billing)), ['default', null], 'provider failed')
    for (const [instance, id] of [
      ['removed', 'gone'],
      ['default', 'retired']
    ]) {
      const row = engine.addSession(`${instance}-${id}`, used('billing', instance, id, engine.snapshot.sequence + 100))
      engine.emit({ kind: 'sessionChanged', session: row })
      await settle()
      assert.equal(await configured(() => f.controller.openDraft(billing)), undefined, 'keep the ready draft')
      await f.controller.openDraft(ledger)
      assert.deepEqual(await configured(() => f.controller.openDraft(billing)), ['default', null], id)
    }
    assert.equal(f.controller.actionError, undefined)
  } finally {
    f.close()
  }
})

test("returning to an empty draft keeps the user's pick until the Project uses another model", async () => {
  const { engine, f, configured } = await open((engine) => {
    engine.addSession('s1', used('ledger', 'default', 'codex-a', 10))
  })
  try {
    assert.deepEqual(await configured(() => f.controller.openDraft(ledger)), ['default', 'codex-a'])
    await f.controller.configure('codex-b')
    await f.controller.select('s1')
    await settle()
    assert.equal(await configured(() => f.controller.openDraft()), undefined, 'the pick stays')
    await f.controller.select('s1')
    const summary = { ...engine.snapshot.sessions[0], ...used('ledger', 'claude', 'claude-a', 20).summary }
    engine.snapshot.sessions = [summary]
    engine.emit({ kind: 'sessionChanged', session: summary })
    await settle()
    assert.deepEqual(await configured(() => f.controller.openDraft()), ['claude', 'claude-a'])
  } finally {
    f.close()
  }
})

test('returning to New session after a late provider check keeps the ready draft', async () => {
  const { engine, f, configured } = await open((engine) => {
    engine.snapshot.providerChecks[0].checking = true
    engine.addSession('s1', used('ledger', 'default', 'codex-a', 10))
  })
  try {
    assert.deepEqual(await configured(() => f.controller.openDraft(ledger)), ['default', null])
    const check = { ...engine.snapshot.providerChecks[0], checking: false }
    engine.emit({ kind: 'providerCheckChanged', check })
    await settle()
    await f.controller.configure('codex-b')
    await f.controller.select('s1')
    await settle()
    assert.equal(await configured(() => f.controller.openDraft()), undefined, 'no implicit provider refresh')
    assert.deepEqual(
      await configured(() => f.controller.configure()),
      ['default', null],
      'explicit refresh still works'
    )
  } finally {
    f.close()
  }
})
