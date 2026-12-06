import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { composerBlockText } from '../../apps/desktop/src/components/composer/composer-availability.ts'
import { RealProviders } from '../../apps/desktop/src/real-source/provider-source.ts'
import { createRealWorkControlSource } from '../../apps/desktop/src/real-source/work-control-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { HistoryReader } from '../../apps/desktop/src/app-source/history-reader.ts' */
/** @import { CommandReceipt, ModelInfo, ModelSelection, SessionSummary, SkillSelection, Snapshot, StorageFault } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {ModelSelection} */
const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
/** @type {ModelInfo} */
const model = { id: 'model-a', label: 'Model A', efforts: ['high'], defaultEffort: 'high', isDefault: true }
const platform = { chooseWorkspace: async () => null }
/** @type {(command: { commandId: string; sessionId?: string }, accepted?: boolean, error?: string | null) => CommandReceipt} */
const receipt = (command, accepted = true, error = null) => ({
  commandId: command.commandId,
  sessionId: command.sessionId ?? null,
  projectId: null,
  turnId: null,
  accepted,
  error
})

async function fixture() {
  const commands = []
  let id = 0
  let queue = async (command) => receipt(command)
  let edit = async (command) => receipt(command)
  const submit = (command) => {
    commands.push(command)
    if (command.kind === 'queueMessage') return queue(command)
    if (command.kind === 'editQueuedMessage') return edit(command)
    return Promise.resolve(receipt(command))
  }
  const providers = new RealProviders(submit)
  const workControl = createRealWorkControlSource(submit)
  /** @type {SessionSummary[]} */
  const summaries = ['s1', 's2'].map((sessionId) =>
    partialWire({
      id: sessionId,
      provider: 'Codex',
      providerInstance: 'default',
      latestModelSelection: selection,
      continuationUnavailableReason: null,
      queue: { entries: [], paused: false, pauseReason: null }
    })
  )
  const epoch = 'epoch-1'
  // Each selected Session has a working latest Turn in its current control state.
  /** @type {HistoryReader} */
  const historyReader = partialWire({
    control: async (sessionId) =>
      partialWire({
        epoch,
        sequence: 1,
        sessionId,
        summary: snapshot.sessions.find((summary) => summary.id === sessionId),
        latestTurn: { id: `turn-${sessionId}`, sessionId, position: 1, status: 'working' },
        runtimePresent: true,
        pendingRequests: []
      }),
    turns: async (sessionId) => ({
      epoch,
      sequence: 1,
      sessionId,
      parentId: null,
      collectionRevision: null,
      entries: [],
      beforeCursor: null,
      afterCursor: null,
      hasOlder: false,
      hasNewer: false
    })
  })
  /** @type {Snapshot} */
  let snapshot = partialWire({
    epoch,
    sequence: 1,
    projects: [],
    sessions: summaries,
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
        capabilities: { questions: false, steering: true },
        availability: { executable: 'codex', version: '1', compatibility: { status: 'supported' }, models: [model] },
        lastSuccessfulCatalog: null
      }
    ]
  })
  let observer
  const source = {
    historyReader,
    providers,
    workControl,
    commandId: () => `command-${++id}`,
    submit,
    connect(next) {
      observer = next
      return {
        select: async () => {},
        close: () => {
          providers.close()
          workControl.close()
        }
      }
    }
  }
  const controller = new SessionController(source, platform)
  const emit = (next = snapshot) => {
    snapshot = next
    providers.update(snapshot)
    workControl.update(snapshot, false)
    observer.snapshot(snapshot)
    workControl.publish()
  }
  emit()
  await setImmediate()
  await controller.select('s1')
  return {
    controller,
    commands,
    emit,
    readSnapshot: () => snapshot,
    setQueue: (fn) => (queue = fn),
    setEdit: (fn) => (edit = fn),
    close: () => controller.close()
  }
}

test('unsupported steering and configuration cannot fall through to a fresh Turn or launch draft', async () => {
  const f = await fixture()
  try {
    f.controller.setDraft('Keep this instruction')
    const before = f.commands.length
    await f.controller.send('steer')
    assert.match(f.controller.composer.status().error, /steering is unavailable/i)
    f.controller.configureWork({ runtimeMode: 'read-only' })
    await setImmediate()
    assert.equal(f.commands.length, before)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'Keep this instruction')
    assert.equal(
      f.commands.some((command) => command.kind === 'sendMessage' || command.kind === 'configure'),
      false
    )

    await f.controller.select()
    f.controller.setDraft('Keep launch draft')
    const afterSelection = f.commands.length
    await f.controller.send('queue')
    assert.equal(f.commands.length, afterSelection)
    assert.equal(f.controller.composer.readDraft({ kind: 'draft', id: 'new' }), 'Keep launch draft')
  } finally {
    f.close()
  }
})

test('queue preserves per-Session drafts through refusal, lost receipt and navigation', async () => {
  const f = await fixture()
  try {
    f.controller.setDraft('For the first Session')
    f.setQueue(async (command) => receipt(command, false, 'Queue refused'))
    await f.controller.send('queue')
    assert.match(f.controller.composer.status().error, /queue refused/i)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'For the first Session')

    f.setQueue(async () => {
      throw new Error('Receipt lost')
    })
    await f.controller.send('queue')
    assert.match(f.controller.composer.status().error, /receipt lost/i)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'For the first Session')

    let settle
    f.setQueue((command) => new Promise((resolve) => (settle = () => resolve(receipt(command)))))
    const pending = f.controller.send('queue')
    await f.controller.select('s2')
    f.controller.setDraft('For the second Session')
    settle()
    await pending
    assert.equal(f.controller.read().selected, 's2')
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), '')
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's2' }), 'For the second Session')
    assert.deepEqual(
      f.commands
        .filter((command) => command.kind === 'queueMessage')
        .map(({ sessionId, text }) => ({ sessionId, text })),
      Array.from({ length: 3 }, () => ({ sessionId: 's1', text: 'For the first Session' }))
    )
  } finally {
    f.close()
  }
})

test('queue does not bypass storage, continuation or provider version blocks', async () => {
  const f = await fixture()
  try {
    f.controller.setDraft('Preserve blocked work')
    const initial = f.readSnapshot()
    const before = f.commands.length
    /** @type {Snapshot[]} */
    const blockedSnapshots = [
      { ...initial, storage: partialWire({ error: 'Disk unavailable' }) },
      { ...initial, runtimeRecoveryError: 'Runtime unavailable' },
      {
        ...initial,
        sessions: initial.sessions.map((session) =>
          session.id === 's1' ? { ...session, continuationUnavailableReason: 'Continuation unavailable' } : session
        )
      },
      {
        ...initial,
        providerChecks: initial.providerChecks.map((check) => ({
          ...check,
          availability: {
            ...check.availability,
            compatibility: { status: 'broken', message: 'Install a supported version.' }
          }
        }))
      }
    ]
    for (const blocked of blockedSnapshots) {
      f.emit(blocked)
      await f.controller.send('queue')
      assert.equal(f.commands.length, before)
      assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'Preserve blocked work')
    }
    f.emit(initial)
    await f.controller.send('queue')
    assert.equal(f.commands.at(-1).kind, 'queueMessage')
  } finally {
    f.close()
  }
})

test('the composer says saving stopped after a refused write, and history unavailable when it cannot be read', async () => {
  const f = await fixture()
  try {
    const initial = f.readSnapshot()
    const path = '/data/history.sqlite3'
    /** @type {[StorageFault, string][]} */
    const cases = [
      ['writeFailed', 'Saving stopped. Restart ByteBite Code to send'],
      ['unreadable', 'History is unavailable']
    ]
    for (const [fault, text] of cases) {
      f.emit({ ...initial, storage: { path, error: 'History write failed: disk I/O error', fault } })
      assert.equal(composerBlockText(f.controller.block), text)
    }
  } finally {
    f.close()
  }
})

test('a closed controller cannot dispatch work actions', async () => {
  const f = await fixture()
  f.controller.setDraft('Leave this unsent')
  f.close()
  const before = f.commands.length
  await f.controller.send('queue')
  await f.controller.send('steer')
  await f.controller.workAction(() => {
    throw new Error('Must not dispatch')
  })
  assert.equal(f.commands.length, before)
})

test('Enter during a working Turn waits for a provider check in flight, then queues under the chosen model', async () => {
  const f = await fixture()
  try {
    f.controller.setDraft('After the check')
    const initial = f.readSnapshot()
    const before = f.commands.length
    // GEN-172: the composer shows the source's reason on Enter; the command is refused locally.
    f.emit({ ...initial, providerChecks: initial.providerChecks.map((check) => ({ ...check, checking: true })) })
    assert.equal(f.controller.composerView.read().work?.selectionReason, 'Provider model catalog is unavailable.')
    await f.controller.send('queue')
    assert.equal(f.commands.length, before, 'nothing is queued while the check runs')
    assert.match(f.controller.composer.status().error, /catalog is unavailable/)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'After the check')

    f.emit(initial)
    assert.equal(f.controller.composerView.read().work?.selectionReason, undefined)
    await f.controller.send('queue')
    const queued = f.commands.at(-1)
    assert.equal(queued.kind, 'queueMessage')
    assert.deepEqual(queued.modelSelection, selection, 'the chosen model and effort are captured')
    assert.equal(queued.text, 'After the check')
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), '')
  } finally {
    f.close()
  }
})

test('an edited queued message that starts meanwhile ends the edit and its text joins the draft', async () => {
  const f = await fixture()
  try {
    const initial = f.readSnapshot()
    const entry = { id: 'q1', text: 'Original', modelSelection: selection, runtimeMode: 'Default', workModes: null }
    const withQueue = (entries) => ({
      ...initial,
      sessions: initial.sessions.map((session) =>
        session.id === 's1' ? { ...session, queue: { entries, paused: false, pauseReason: null } } : session
      )
    })
    f.emit(withQueue([entry]))
    // An unchanged edit ends quietly.
    f.controller.composer.beginEdit('s1', entry)
    f.emit(withQueue([]))
    assert.equal(f.controller.composer.editing(), undefined)
    assert.equal(f.controller.composer.status().error, undefined)

    f.emit(withQueue([entry]))
    f.controller.setDraft('Mine')
    f.controller.composer.beginEdit('s1', entry)
    f.controller.composer.setEditText('Changed')
    assert.equal(f.controller.composer.readDraft(), 'Mine', 'editing leaves the draft alone')
    f.emit(withQueue([]))
    assert.equal(f.controller.composer.editing(), undefined)
    assert.equal(f.controller.composer.readDraft(), 'Mine\n\nChanged')
    assert.match(f.controller.composer.status().error, /no longer queued/)
  } finally {
    f.close()
  }
})

test('a queued message edited down to no Skills saves an empty list, and edited Skills survive it leaving', async () => {
  const f = await fixture()
  try {
    const initial = f.readSnapshot()
    /** @type {SkillSelection} */
    const review = {
      providerInstance: 'default',
      workspace: '/workspace',
      name: 'review',
      source: 'project',
      userInvocationOnly: false
    }
    const entry = {
      id: 'q1',
      text: 'Original',
      skills: [review],
      modelSelection: selection,
      runtimeMode: 'Default',
      workModes: null
    }
    const withQueue = (entries) => ({
      ...initial,
      sessions: initial.sessions.map((session) =>
        session.id === 's1' ? { ...session, queue: { entries, paused: false, pauseReason: null } } : session
      )
    })
    f.emit(withQueue([entry]))
    f.controller.composer.beginEdit('s1', entry)
    f.controller.composer.removeSkill('review')
    await f.controller.composer.saveEdit()
    const saved = f.commands.findLast((command) => command.kind === 'editQueuedMessage')
    assert.deepEqual(saved.skills, [], 'removing the last pill clears the queued Skills')

    // A Skill-only edit whose message starts meanwhile keeps its pill in the draft.
    const skillOnly = { ...entry, text: '', skills: [] }
    f.emit(withQueue([skillOnly]))
    f.controller.setDraft('')
    f.controller.composer.beginEdit('s1', skillOnly)
    f.controller.composer.addSkill(review)
    f.emit(withQueue([]))
    assert.equal(f.controller.composer.editing(), undefined)
    assert.deepEqual(
      f.controller.composer.readSkills().map((chosen) => chosen.name),
      ['review']
    )
    assert.match(f.controller.composer.status().error, /no longer queued\. The edited Skills are in the draft/)
  } finally {
    f.close()
  }
})

test('a save refused for another reason after the message left the queue still puts the text in the draft', async () => {
  const f = await fixture()
  try {
    const initial = f.readSnapshot()
    const entry = { id: 'q1', text: 'Original', modelSelection: selection, runtimeMode: 'Default', workModes: null }
    const withQueue = (entries) => ({
      ...initial,
      sessions: initial.sessions.map((session) =>
        session.id === 's1' ? { ...session, queue: { entries, paused: false, pauseReason: null } } : session
      )
    })
    // A Steer of the message settles while its save is in flight: the engine refused the save
    // for the pending Steer, or its reply was lost, and the message is gone from the queue.
    for (const outcome of [
      (command) => receipt(command, false, 'Wait for the steering request for this message to settle'),
      () => {
        throw new Error('The reply was lost')
      }
    ]) {
      f.emit(withQueue([entry]))
      f.controller.setDraft('')
      f.controller.composer.beginEdit('s1', entry)
      f.controller.composer.setEditText('Revised')
      /** @type {() => void} */
      let reply = () => {}
      f.setEdit(
        (command) =>
          new Promise((resolve, reject) => {
            reply = () => {
              try {
                resolve(outcome(command))
              } catch (error) {
                reject(error)
              }
            }
          })
      )
      const saving = f.controller.composer.saveEdit()
      await setImmediate()
      f.emit(withQueue([]))
      assert.ok(f.controller.composer.editing()?.saving, 'the edit waits for its receipt')
      reply()
      await saving
      assert.equal(f.controller.composer.editing(), undefined)
      assert.equal(f.controller.composer.readDraft(), 'Revised')
      assert.match(f.controller.composer.status().error, /no longer queued\. The edited text is in the draft/)
    }
  } finally {
    f.close()
  }
})

test('a second Delete click while the first is pending sends nothing', async () => {
  const f = await fixture()
  try {
    const before = f.commands.length
    await Promise.all([f.controller.removeQueued('s1', 'q1'), f.controller.removeQueued('s1', 'q1')])
    assert.deepEqual(
      f.commands.slice(before).map((command) => command.kind),
      ['removeQueuedMessage']
    )
  } finally {
    f.close()
  }
})

test('a folded queue stays folded across a Session switch for the app run', async () => {
  const f = await fixture()
  try {
    f.controller.composer.setQueueCollapsed(true)
    await f.controller.select('s2')
    await f.controller.select('s1')
    assert.equal(f.controller.composer.read().queueCollapsed, true)
  } finally {
    f.close()
  }
})
