import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectTransport, disconnectTransport, importRealSource } from './scripted-engine-connection.ts'

// The real controller, composer, attachment intake and source; only the Tauri
// transport is replaced by a small engine that answers connect, reads and
// dispatches, prepares attachments and emits native drop events.
const { createRealSessionSource, SessionController } = await importRealSource(async () => ({
  ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
  ...(await import('../../apps/desktop/src/app/session-controller.ts'))
}))
const { partialWire } = await import('./wire-fixture.ts')
/** @import { AttachmentDragEvent } from '../../apps/desktop/src/app-source/attachment-source.ts' */
/** @import { Command, CommandReceipt, HistoryPage, MessageAttachment, ModelSelection, ProviderCheck, SessionControl, SessionSummary, Snapshot, TurnOverview, TurnStatus } from '../../apps/desktop/src/generated/contracts.ts' */

const epoch = 'epoch-1'
/** @type {ModelSelection} */
const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
/** @type {ProviderCheck} */
const check = partialWire({
  providerInstance: 'default',
  provider: 'Codex',
  checking: false,
  error: null,
  capabilities: { questions: false, steering: true },
  availability: {
    executable: 'Codex',
    version: '1',
    compatibility: { status: 'supported' },
    models: [{ id: 'model-a', label: 'A', efforts: ['high'], defaultEffort: 'high', isDefault: true }]
  },
  lastSuccessfulCatalog: null
})

/**
 * A saved Session as the engine reports it.
 * @typedef {{ id: string; turn?: TurnStatus; steerableTurnId?: string; interrupted?: boolean }} SessionSpec
 */
/** @type {(spec: SessionSpec) => SessionSummary} */
const summary = ({ id, turn = 'completed', steerableTurnId }) =>
  partialWire({
    id,
    title: id,
    provider: 'Codex',
    providerInstance: 'default',
    latestModelSelection: selection,
    latestTurnStatus: turn,
    steerableTurnId: steerableTurnId ?? null,
    continuationUnavailableReason: null,
    pendingRequests: 0,
    pendingQuestions: 0,
    queue: { entries: [], paused: false, pauseReason: null }
  })
/** @type {(spec: SessionSpec) => TurnOverview} */
const latestTurn = ({ id, turn = 'completed', steerableTurnId }) =>
  partialWire({ id: steerableTurnId ?? `${id}-turn`, sessionId: id, position: 1, status: turn })

/** @param {SessionSpec[]} specs */
function startEngine(specs) {
  /** @type {Map<string, CommandReceipt>} */
  const receipts = new Map()
  /** @type {Set<(event: { payload: AttachmentDragEvent }) => void>} */
  const dropListeners = new Set()
  const engine = {
    /** @type {((message: unknown) => void) | undefined} */
    channel: undefined,
    /** @type {Snapshot} */
    snapshot: partialWire({
      epoch,
      sequence: 1,
      projects: [],
      sessions: specs.map(summary),
      storage: null,
      runtimeRecoveryError: null,
      providerProfiles: [],
      restartContinuations: [],
      draft: null,
      providerChecks: [check]
    }),
    /** Every command the host received. */
    dispatched: /** @type {Command[]} */ ([]),
    /** @type {(command: Command) => string | undefined} */
    refuse: () => undefined,
    /** Holds a dispatch until the test releases it. */
    /** @type {(command: Command) => boolean} */
    hold: () => false,
    /** @type {(() => void)[]} */
    held: [],
    /** Attachment names whose preparation waits for `finishPreparing`. */
    slow: new Set(),
    /** @type {Map<string, () => void>} */
    preparing: new Map(),
    dropListeners,
    /** @param {AttachmentDragEvent} payload */
    drop(payload) {
      for (const listener of dropListeners) listener({ payload })
    },
    releaseHeld() {
      for (const release of engine.held.splice(0)) release()
    },
    /** @param {string} name */
    finishPreparing(name) {
      engine.preparing.get(name)?.()
    },
    /** @returns {SessionControl} */
    control(sessionId) {
      const spec = specs.find((entry) => entry.id === sessionId)
      assert.ok(spec, `unknown Session ${sessionId}`)
      const turn = latestTurn(spec)
      return partialWire({
        epoch,
        sequence: engine.snapshot.sequence,
        sessionId,
        summary: summary(spec),
        latestTurn: turn,
        runtimePresent: false,
        pendingRequests: [],
        ...(spec.interrupted
          ? {
              restartContinuation: {
                sessionId,
                turnId: turn.id,
                reason: 'Work may have taken effect',
                canContinue: true,
                autoContinueAt: null
              }
            }
          : {})
      })
    },
    /** @returns {CommandReceipt} */
    decide(command) {
      const error = engine.refuse(command)
      return {
        commandId: command.commandId,
        accepted: !error,
        sessionId: 'sessionId' in command ? command.sessionId : null,
        turnId: null,
        projectId: null,
        error: error ?? null
      }
    },
    /** @param {string} name */
    listen(name, handler) {
      // The notification host's (GEN-41) and Keep awake's (GEN-44) events are not this test's concern.
      if (name === 'notification-clicked' || name === 'app-foreground' || name === 'keep-awake-changed') return () => {}
      assert.equal(name, 'message-attachment-drop')
      dropListeners.add(handler)
      return () => dropListeners.delete(handler)
    },
    async invoke(name, args) {
      if (name === 'connect') return engine.snapshot
      if (name === 'read_session_control') return engine.control(args.sessionId)
      if (name === 'read_session_history')
        return /** @type {HistoryPage<TurnOverview>} */ ({
          epoch,
          sequence: engine.snapshot.sequence,
          sessionId: args.sessionId,
          parentId: null,
          collectionRevision: null,
          entries: [],
          beforeCursor: null,
          afterCursor: null,
          hasOlder: false,
          hasNewer: false
        })
      if (name === 'prepare_message_attachment') {
        const fileName = args.input.kind === 'selectedPath' ? args.input.path.split('/').at(-1) : args.input.name
        if (engine.slow.has(fileName))
          await new Promise((resolve) => engine.preparing.set(fileName, () => resolve(undefined)))
        return /** @type {MessageAttachment} */ ({
          id: `host-${fileName}`,
          name: fileName,
          kind: 'text',
          mimeType: 'text/plain',
          sizeBytes: 5
        })
      }
      if (name === 'remove_draft_attachment') return null
      if (name !== 'dispatch') throw new Error(`Unexpected ${name}`)
      const { command } = args
      engine.dispatched.push(command)
      if (engine.hold(command)) await new Promise((resolve) => engine.held.push(() => resolve(undefined)))
      if (!receipts.has(command.commandId)) receipts.set(command.commandId, engine.decide(command))
      return receipts.get(command.commandId)
    }
  }
  connectTransport(engine)
  return engine
}

const platform = { chooseWorkspace: async () => null }
const tick = () => setImmediate()

/** @param {SessionSpec[]} specs */
async function controllerFor(specs) {
  const engine = startEngine(specs)
  const source = createRealSessionSource()
  const controller = new SessionController(source, platform)
  await tick()
  return {
    engine,
    source,
    controller,
    /** @param {string} id */
    async select(id) {
      await controller.select(id)
      await tick()
      assert.equal(controller.read().control?.sessionId, id)
    },
    close() {
      controller.close()
      disconnectTransport()
    }
  }
}

/** What the Session screen shows: the composer error of the target in view, else its action error. */
const shownError = (/** @type {InstanceType<typeof SessionController>} */ controller) =>
  controller.composerStatus.error ?? controller.actionError
/** @param {string} name */
const textFile = (name) => new File([name], name, { type: 'text/plain' })
const of = (/** @type {Command[]} */ commands, /** @type {Command['kind']} */ kind) =>
  commands.filter((command) => command.kind === kind)

test('a refused send stays with its Session and a later action error in that Session is visible', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  f.engine.refuse = (command) =>
    command.kind === 'sendMessage' && command.sessionId === 'a'
      ? 'Send refused.'
      : command.kind === 'renameSession'
        ? 'Rename refused.'
        : undefined
  try {
    await f.select('a')
    f.controller.setDraft('Run the checks')
    await f.controller.send()
    assert.equal(shownError(f.controller), 'Send refused.')

    await f.select('b')
    assert.equal(shownError(f.controller), undefined)

    await f.select('a')
    assert.equal(shownError(f.controller), 'Send refused.')
    await f.controller.action({
      kind: 'renameSession',
      commandId: f.controller.commandId(),
      sessionId: 'a',
      title: 'x'
    })
    assert.equal(shownError(f.controller), 'Rename refused.')
    assert.equal(f.controller.composer.readDraft(), 'Run the checks')
  } finally {
    f.close()
  }
})

test('a New session configuration in flight leaves an existing Session free to send and queue', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b', turn: 'working', steerableTurnId: 'b-turn' }])
  f.engine.hold = (command) => command.kind === 'configure'
  try {
    const configuring = f.controller.configure('model-a', 'high')
    assert.deepEqual(f.controller.block, { kind: 'updating-target' })

    await f.select('a')
    assert.equal(f.controller.block, undefined)
    f.controller.setDraft('Run the checks')
    await f.controller.send()
    assert.deepEqual(
      of(f.engine.dispatched, 'sendMessage').map((command) => 'sessionId' in command && command.sessionId),
      ['a']
    )
    assert.equal(f.controller.composer.readDraft(), '')

    await f.select('b')
    assert.deepEqual(f.controller.block, { kind: 'turn-working' })
    f.controller.setDraft('Then update the notes')
    await f.controller.send('queue')
    assert.deepEqual(
      of(f.engine.dispatched, 'queueMessage').map((command) => 'sessionId' in command && command.sessionId),
      ['b']
    )

    // The draft itself still waits for its configuration.
    await f.controller.select()
    await tick()
    assert.deepEqual(f.controller.block, { kind: 'updating-target' })
    f.engine.releaseHeld()
    await configuring
    assert.notDeepEqual(f.controller.block, { kind: 'updating-target' })
  } finally {
    f.close()
  }
})

test('Stop clicked twice sends one interrupt, shows progress, and never stays waiting for a missed update', async (t) => {
  /** @type {SessionSpec} */
  const working = { id: 'b', turn: 'working', steerableTurnId: 'b-turn' }
  const f = await controllerFor([{ id: 'a' }, working])
  const interrupts = () => of(f.engine.dispatched, 'interrupt')
  // Only the first interrupt waits for the test, so an unfenced repeat would still finish.
  f.engine.hold = (command) => command.kind === 'interrupt' && interrupts().length === 1
  const requested = () => f.controller.composerView.read().stopRequested
  try {
    await f.select('b')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const first = f.controller.stop()
    await f.controller.stop()
    assert.equal(interrupts().length, 1, 'a second click before the engine answers sends nothing')
    assert.equal(requested(), true, 'Stop shows progress at once')

    // The engine accepts, but its Turn update never arrives.
    f.engine.releaseHeld()
    await first
    assert.equal(requested(), true)
    await f.controller.stop()
    assert.equal(interrupts().length, 1)
    t.mock.timers.tick(5000)
    assert.equal(requested(), false, 'a missed update offers Stop again')
    await f.controller.stop()
    assert.equal(interrupts().length, 2)

    // A refusal offers Stop again at once and says why.
    t.mock.timers.tick(5000)
    f.engine.refuse = (command) => (command.kind === 'interrupt' ? 'Stop was refused.' : undefined)
    await f.controller.stop()
    assert.equal(requested(), false)
    assert.equal(shownError(f.controller), 'Stop was refused.')
    f.engine.refuse = () => undefined

    // The engine's own state takes over once it reports the Turn stopping.
    await f.controller.stop()
    assert.equal(requested(), true)
    working.turn = 'stopping'
    await f.select('a')
    await f.select('b')
    assert.equal(requested(), false)
    assert.equal(f.controller.read().control?.latestTurn?.status, 'stopping')
  } finally {
    f.close()
  }
})

test('overlapping Stops keep their own deadline and a stale refusal cannot release a newer Stop', async (t) => {
  const f = await controllerFor([
    { id: 'a', turn: 'working' },
    { id: 'b', turn: 'working' }
  ])
  const interrupts = () => of(f.engine.dispatched, 'interrupt')
  const requested = () => f.controller.composerView.read().stopRequested
  f.engine.hold = (command) => command.kind === 'interrupt'
  try {
    await f.select('a')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const stopA = f.controller.stop()
    t.mock.timers.tick(1000)
    await f.select('b')
    assert.equal(requested(), false)
    const stopB = f.controller.stop()
    assert.equal(requested(), true)
    await f.select('a')
    assert.equal(requested(), true, "another Session's Stop leaves this Stop in progress")
    const repeatA = f.controller.stop()
    await tick()
    assert.equal(interrupts().length, 2)
    await repeatA

    t.mock.timers.tick(4000)
    assert.equal(requested(), false, "Session A's Stop expires first")
    const retryA = f.controller.stop()
    assert.equal(requested(), true)
    const firstStopId = interrupts()[0].commandId
    f.engine.refuse = (command) => (command.commandId === firstStopId ? 'Old Stop was refused.' : undefined)
    f.engine.held.shift()?.()
    await stopA
    assert.equal(requested(), true, 'the old receipt cannot release the newer Stop')
    assert.equal(shownError(f.controller), undefined)

    await f.select('b')
    assert.equal(requested(), true)
    t.mock.timers.tick(1000)
    assert.equal(requested(), false, "Session B's own deadline releases it")
    await f.select('a')
    assert.equal(requested(), true)
    f.engine.releaseHeld()
    await Promise.all([stopB, retryA])
  } finally {
    f.engine.releaseHeld()
    f.close()
  }
})

test('an action that fails after switching Sessions shows its error only in its own Session', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  f.engine.refuse = (command) =>
    command.kind === 'sendMessage' && command.sessionId === 'b'
      ? 'Send refused.'
      : command.kind === 'renameSession'
        ? 'Rename refused.'
        : undefined
  f.engine.hold = (command) => command.kind === 'renameSession'
  try {
    await f.select('b')
    f.controller.setDraft('Run the checks')
    await f.controller.send()
    assert.equal(shownError(f.controller), 'Send refused.')

    await f.select('a')
    const renaming = f.controller.action({
      kind: 'renameSession',
      commandId: f.controller.commandId(),
      sessionId: 'a',
      title: 'x'
    })
    await tick()
    await f.select('b')
    f.engine.releaseHeld()
    assert.equal(await renaming, false)
    // Session B keeps its own latest error; A's failure neither shows nor clears it.
    assert.equal(shownError(f.controller), 'Send refused.')

    await f.select('a')
    assert.equal(shownError(f.controller), 'Rename refused.')
    await f.select('b')
    assert.equal(shownError(f.controller), 'Send refused.')
  } finally {
    f.close()
  }
})

test('a sidebar action on another Session reports where the user acted', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  f.engine.refuse = (command) => (command.kind === 'deleteSession' ? 'Delete refused.' : undefined)
  try {
    await f.select('a')
    const deleting = f.controller.action({
      kind: 'deleteSession',
      commandId: f.controller.commandId(),
      sessionId: 'b',
      removeWorktree: false
    })
    assert.equal(await deleting, false)
    assert.equal(shownError(f.controller), 'Delete refused.', 'the refusal shows in the Session in view')
    await f.select('b')
    assert.equal(shownError(f.controller), undefined, 'the other Session shows nothing of it')
  } finally {
    f.close()
  }
})

test('Cancel auto-continue clicked twice while pending sends once', async () => {
  const f = await controllerFor([{ id: 'a', turn: 'interrupted', interrupted: true }])
  f.engine.hold = (command) => command.kind === 'cancelRestartContinuation'
  try {
    await f.select('a')
    const offer = f.controller.restartContinuation
    assert.ok(offer)
    const first = f.controller.cancelRestart('a', offer.turnId)
    const second = f.controller.cancelRestart('a', offer.turnId)
    await tick()
    f.engine.releaseHeld()
    await Promise.all([first, second])
    assert.equal(of(f.engine.dispatched, 'cancelRestartContinuation').length, 1)
  } finally {
    f.close()
  }
})

test('Continue clicked twice while pending sends once', async () => {
  const f = await controllerFor([{ id: 'a', turn: 'interrupted', interrupted: true }])
  f.engine.hold = (command) => command.kind === 'continueInterruptedTurn'
  // Like the engine, a second continuation of the same Turn is refused.
  f.engine.refuse = (command) =>
    command.kind === 'continueInterruptedTurn' && of(f.engine.dispatched, command.kind).length > 1
      ? 'Already continued.'
      : undefined
  try {
    await f.select('a')
    const offer = f.controller.restartContinuation
    assert.ok(offer)
    const first = f.controller.continueRestart('a', offer.turnId)
    const second = f.controller.continueRestart('a', offer.turnId)
    await tick()
    f.engine.releaseHeld()
    await Promise.all([first, second])
    assert.equal(of(f.engine.dispatched, 'continueInterruptedTurn').length, 1)
    assert.equal(shownError(f.controller), undefined)
  } finally {
    f.close()
  }
})

test('steering with a queued message clicked twice while pending sends once', async () => {
  const f = await controllerFor([{ id: 'a', turn: 'working', steerableTurnId: 't1' }])
  f.engine.hold = (command) => command.kind === 'steerQueuedMessage'
  try {
    await f.select('a')
    const first = f.controller.steerQueued('a', 'queued-1', 't1')
    const second = f.controller.steerQueued('a', 'queued-1', 't1')
    await tick()
    f.engine.releaseHeld()
    await Promise.all([first, second])
    assert.equal(of(f.engine.dispatched, 'steerQueuedMessage').length, 1)
    // Once settled, steering again is a new deliberate action.
    const third = f.controller.steerQueued('a', 'queued-2', 't1')
    await tick()
    f.engine.releaseHeld()
    await third
    assert.equal(of(f.engine.dispatched, 'steerQueuedMessage').length, 2)
  } finally {
    f.close()
  }
})

test('attachment preparation pending in one Session leaves another Session free to send and edit', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  f.engine.slow.add('slow.pdf')
  const attachments = f.source.attachments
  try {
    await f.select('a')
    f.controller.composer.files('paste', [new File(['pdf'], 'slow.pdf', { type: 'application/pdf' })])
    const sendingA = f.controller.send()
    await tick()
    assert.equal(f.controller.composerStatus.sending, true)

    await f.select('b')
    assert.equal(f.controller.composerStatus.sending, undefined)
    assert.notEqual(f.controller.block?.kind, 'sending')
    f.controller.composer.files('paste', [textFile('notes.txt')])
    f.controller.composer.files('paste', [textFile('extra.txt')])
    await tick()
    const target = { kind: /** @type {const} */ ('session'), id: 'b' }
    const extra = attachments.draft(target).find((item) => item.name === 'extra.txt')
    assert.ok(extra)
    f.controller.removeAttachment(extra.id)
    await tick()
    assert.deepEqual(
      attachments.draft(target).map((item) => item.name),
      ['notes.txt']
    )
    f.controller.setDraft('Session B keeps working')
    await f.controller.send()
    assert.deepEqual(
      of(f.engine.dispatched, 'submitAttachedMessage').map((command) =>
        command.kind === 'submitAttachedMessage' ? [command.target, command.attachmentIds] : undefined
      ),
      [[{ kind: 'session', sessionId: 'b' }, ['host-notes.txt']]]
    )
    assert.equal(f.controller.composer.readDraft(target), '')

    f.engine.finishPreparing('slow.pdf')
    await sendingA
    const sent = of(f.engine.dispatched, 'submitAttachedMessage')
    assert.equal(sent.length, 2)
    assert.deepEqual(sent[1].kind === 'submitAttachedMessage' && sent[1].target, { kind: 'session', sessionId: 'a' })
    assert.equal(f.controller.composer.status({ kind: 'session', id: 'a' }).sending, false)
  } finally {
    f.close()
  }
})

test('a native drop attaches only to a mounted composer that accepts it', async () => {
  const f = await controllerFor([{ id: 'a' }])
  const attachments = f.source.attachments
  const target = { kind: /** @type {const} */ ('session'), id: 'a' }
  const names = () => attachments.draft(target).map((item) => item.name)
  try {
    await f.select('a')

    // No composer in view (Settings open): nothing listens and nothing is attached.
    f.engine.drop({ kind: 'enter', id: 1 })
    f.engine.drop({ kind: 'drop', id: 1, paths: ['/tmp/ignored.txt'] })
    await tick()
    assert.equal(f.controller.composerStatus.dragging, undefined)
    assert.deepEqual(names(), [])

    // A visible composer takes the drop for the target captured on entry.
    let accepts = true
    const release = f.controller.composer.listenDrag(() => accepts)
    await tick()
    f.engine.drop({ kind: 'enter', id: 2 })
    assert.equal(f.controller.composerStatus.dragging, true)
    f.engine.drop({ kind: 'drop', id: 2, paths: ['/tmp/kept.txt'] })
    assert.equal(f.controller.composerStatus.dragging, false)
    await tick()
    assert.deepEqual(names(), ['kept.txt'])

    // Covered by a dialog or switching Sessions: no drop indicator and nothing attached.
    accepts = false
    f.engine.drop({ kind: 'enter', id: 3 })
    assert.equal(f.controller.composerStatus.dragging, false)
    f.engine.drop({ kind: 'drop', id: 3, paths: ['/tmp/covered.txt'] })
    // A dialog that opens mid-gesture also refuses the drop.
    accepts = true
    f.engine.drop({ kind: 'enter', id: 4 })
    accepts = false
    f.engine.drop({ kind: 'drop', id: 4, paths: ['/tmp/late-dialog.txt'] })
    await tick()
    assert.deepEqual(names(), ['kept.txt'])

    // Unmounting mid-gesture (Settings opened) clears the indicator and stops listening.
    accepts = true
    f.engine.drop({ kind: 'enter', id: 5 })
    assert.equal(f.controller.composerStatus.dragging, true)
    release()
    assert.equal(f.controller.composerStatus.dragging, false)
    assert.equal(f.engine.dropListeners.size, 0)
    f.engine.drop({ kind: 'drop', id: 5, paths: ['/tmp/after-unmount.txt'] })
    await tick()
    assert.deepEqual(names(), ['kept.txt'])
  } finally {
    f.close()
  }
})

test('the engine watches usage limits while any view shows them', async () => {
  const f = await controllerFor([{ id: 'a' }])
  try {
    const watching = () =>
      f.engine.dispatched.flatMap((command) => (command.kind === 'watchUsageLimits' ? [command.watching] : []))
    const popover = f.controller.watchUsageLimits()
    const page = f.controller.watchUsageLimits()
    popover()
    popover()
    assert.deepEqual(watching(), [true], 'one view closing leaves the other watching')
    page()
    assert.deepEqual(watching(), [true, false])
    f.controller.watchUsageLimits()()
    assert.deepEqual(watching(), [true, false, true, false])
  } finally {
    f.close()
  }
})

test('usage limit watches are shared across split panes and release when a pane closes', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  const paneB = new SessionController(f.source.createPane(), f.controller.platform, f.controller)
  try {
    const watching = () =>
      f.engine.dispatched.flatMap((command) => (command.kind === 'watchUsageLimits' ? [command.watching] : []))
    const paneAWatch = f.controller.watchUsageLimits()
    const paneBWatch = paneB.watchUsageLimits()
    assert.deepEqual(watching(), [true])
    // Closing pane B's popover must not stop pane A's active watch.
    paneBWatch()
    assert.deepEqual(watching(), [true])
    // Opening a watch in pane B, closing pane A's watch, then tearing down pane B releases cleanly.
    paneB.watchUsageLimits()
    paneAWatch()
    assert.deepEqual(watching(), [true])
    paneB.close()
    assert.deepEqual(watching(), [true, false])
  } finally {
    paneB.close()
    f.close()
  }
})

test('typing in one split pane does not notify another pane target subscription', async () => {
  const f = await controllerFor([{ id: 'a' }, { id: 'b' }])
  const paneB = new SessionController(f.source.createPane(), f.controller.platform, f.controller)
  try {
    await f.select('a')
    paneB.showPane('b')
    await tick()
    let paneBNotifications = 0
    const stop = paneB.composer.subscribeTarget(() => {
      paneBNotifications++
    })
    const beforeSnapshot = paneB.composer.readTarget()
    f.controller.setDraft('hello')
    f.controller.setDraft('hello world')
    assert.equal(paneBNotifications, 0)
    assert.equal(paneB.composer.readTarget(), beforeSnapshot)
    paneB.setDraft('draft in b')
    assert.equal(paneBNotifications, 1)
    assert.notEqual(paneB.composer.readTarget(), beforeSnapshot)
    stop()
  } finally {
    paneB.close()
    f.close()
  }
})

test('refreshing usage limits leaves the composer error in view', async () => {
  const f = await controllerFor([{ id: 'a' }])
  f.engine.refuse = (command) => (command.kind === 'renameSession' ? 'Rename refused.' : undefined)
  try {
    await f.select('a')
    await f.controller.action({
      kind: 'renameSession',
      commandId: f.controller.commandId(),
      sessionId: 'a',
      title: 'x'
    })
    assert.equal(shownError(f.controller), 'Rename refused.')
    // Opening the Usage popover or page refreshes on its own; that must not dismiss an unrelated error.
    await f.controller.refreshUsageLimits('open')
    assert.equal(of(f.engine.dispatched, 'openUsageLimits').length, 1)
    assert.equal(of(f.engine.dispatched, 'refreshUsageLimits').length, 0)
    await f.controller.refreshUsageLimits()
    assert.deepEqual(of(f.engine.dispatched, 'refreshUsageLimits').length, 1)
    assert.equal(shownError(f.controller), 'Rename refused.')
  } finally {
    f.close()
  }
})
