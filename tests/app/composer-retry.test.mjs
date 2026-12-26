import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectTransport, disconnectTransport, importRealSource } from './scripted-engine-connection.ts'

// The real composer, controller and source; only the Tauri transport is replaced
// by a small engine that, like the real one, answers a repeated command id with
// its saved receipt.
const { createRealSessionSource, SessionController, ComposerFlow } = await importRealSource(async () => ({
  ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
  ...(await import('../../apps/desktop/src/app/session-controller.ts')),
  ...(await import('../../apps/desktop/src/app/composer-flow.ts'))
}))
const { partialWire } = await import('./wire-fixture.ts')
/** @import { AttachmentTarget } from '../../apps/desktop/src/app-source/attachment-source.ts' */
/** @import { ComposerSendMode } from '../../apps/desktop/src/app/composer-flow.ts' */
/** @import { Command, CommandReceipt, EngineUpdate, MessageAttachment, ModelInfo, ModelSelection, ProviderCheck, SessionSummary, DraftState, Snapshot } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {ModelSelection} */
const selection = { provider: 'Codex', model: 'model-a', effort: 'high' }
/** @type {ModelInfo[]} */
const models = [
  { id: 'model-a', label: 'A', efforts: ['high'], defaultEffort: 'high', isDefault: true },
  { id: 'model-b', label: 'B', efforts: ['high'], defaultEffort: 'high', isDefault: false }
]
/** @type {(providerInstance: string, provider: string) => ProviderCheck} */
const check = (providerInstance, provider) =>
  partialWire({
    providerInstance,
    provider,
    checking: false,
    error: null,
    capabilities: { questions: false, steering: true, attachments: true, imageSteering: provider === 'Codex' },
    availability: { executable: provider, version: '1', compatibility: { status: 'supported' }, models },
    lastSuccessfulCatalog: null
  })
/** @type {SessionSummary} */
const session = partialWire({
  id: 's1',
  provider: 'Codex',
  providerInstance: 'default',
  latestModelSelection: selection,
  latestTurnStatus: 'working',
  steerableTurnId: 't1',
  queue: { entries: [], paused: false, pauseReason: null }
})
/** @type {(workspace: string, revision: string, providerInstance?: string) => DraftState} */
const setup = (workspace, revision, providerInstance = 'default') => ({
  workModeRevision: revision,
  workModes: null,
  providerInstance,
  projectId: null,
  workspace,
  provider: providerInstance === 'default' ? 'Codex' : 'Claude',
  checking: false,
  availability: null,
  selection,
  error: null,
  runtimeMode: 'Default'
})

/** @param {{ sessions?: SessionSummary[]; draft?: DraftState }} [options] */
function startEngine({ sessions = [], draft } = {}) {
  const receipts = new Map()
  const attempts = new Map()
  let revisions = 0
  const engine = {
    channel: undefined,
    /** @type {Snapshot} */
    snapshot: partialWire({
      sequence: 1,
      projects: [],
      sessions,
      storage: null,
      runtimeRecoveryError: null,
      providerProfiles: [],
      restartContinuations: [],
      draft: draft,
      providerChecks: [check('default', 'Codex'), check('other', 'Claude')]
    }),
    /** Every dispatch the host received, including repeats. */
    dispatched: [],
    /** Messages the engine accepted: one entry per committed command. */
    messages: [],
    /** @type {(command: Command, attempt: number) => boolean} */
    unreachable: () => false,
    /** @type {(command: Command, attempt: number) => boolean} */
    loseReply: () => false,
    /** @type {(command: Command) => string | undefined} */
    refuse: () => undefined,
    /** @type {(command: Command, attempt: number) => boolean} */
    holdReply: () => false,
    /** @param {EngineUpdate} update */
    emit(update) {
      engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
      engine.channel({ kind: 'update', event: { sequence: engine.snapshot.sequence, update } })
    },
    /** @param {Partial<DraftState>} patch */
    changeDraft(patch) {
      engine.snapshot.draft = { ...engine.snapshot.draft, ...patch, workModeRevision: `changed-${++revisions}` }
      engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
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
      if (command.kind === 'configure') engine.changeDraft({ workspace: command.workspace, projectId: null })
      else if (command.kind === 'selectProvider') engine.changeDraft({ providerInstance: command.providerInstance })
      else if (command.kind === 'startSession') {
        const current = engine.snapshot.draft
        if (command.expectedDraftRevision !== current.workModeRevision)
          return { ...receipt, accepted: false, error: 'The draft changed before this message was sent.' }
        const sessionId = `started-${engine.messages.length + 1}`
        engine.messages.push({ ...command, workspace: current.workspace, providerInstance: current.providerInstance })
        return { ...receipt, sessionId }
      } else if (['sendMessage', 'queueMessage', 'steerTurn', 'submitAttachedMessage'].includes(command.kind)) {
        const error = engine.refuse(command)
        if (error) return { ...receipt, accepted: false, error, sessionId: command.sessionId }
        engine.messages.push(command)
        return { ...receipt, sessionId: command.sessionId }
      }
      return receipt
    },
    /** @returns {Promise<Snapshot | CommandReceipt | MessageAttachment>} */
    async invoke(name, args) {
      if (name === 'connect') return engine.snapshot
      if (name === 'remove_draft_attachment') return undefined
      if (name === 'prepare_message_attachment')
        return {
          id: `host-${args.input.name}`,
          name: args.input.name,
          mimeType: args.input.name.endsWith('.png') ? 'image/png' : 'text/plain',
          kind: args.input.name.endsWith('.png') ? 'image' : 'text',
          sizeBytes: 5
        }
      if (name !== 'dispatch') throw new Error(`Unexpected ${name}`)
      const { command } = args
      engine.dispatched.push(command)
      const attempt = (attempts.get(command.commandId) ?? 0) + 1
      attempts.set(command.commandId, attempt)
      if (engine.unreachable(command, attempt)) throw new Error('The host could not be reached')
      if (!receipts.has(command.commandId)) receipts.set(command.commandId, engine.decide(command))
      if (engine.loseReply(command, attempt)) throw new Error('The reply was lost')
      if (engine.holdReply(command, attempt)) return new Promise(() => {})
      return receipts.get(command.commandId)
    }
  }
  connectTransport(engine)
  return engine
}

async function composerFor(engine, context) {
  const source = createRealSessionSource()
  const connection = source.connect({ snapshot() {}, event() {}, resync() {}, error() {} })
  await setImmediate()
  const flow = new ComposerFlow(source, () => ({
    beforeSend: () => undefined,
    firstMessageAccepted: () => assert.fail('not a first message'),
    ...context()
  }))
  return {
    source,
    flow,
    close() {
      flow.close()
      connection.close()
      disconnectTransport()
    }
  }
}

/** @type {AttachmentTarget} */
const target = { kind: 'session', id: 's1' }

for (const mode of /** @type {ComposerSendMode[]} */ (['send', 'queue', 'steer'])) {
  test(`a ${mode} whose reply was lost is delivered once when sent again`, async () => {
    const engine = startEngine({ sessions: [session] })
    engine.loseReply = (command, attempt) => attempt === 1
    const { flow, close } = await composerFor(engine, () => ({
      target,
      turnId: 't1',
      block: mode === 'send' ? undefined : { kind: 'turn-working' }
    }))
    try {
      flow.setDraft('Check the failing test')
      await flow.send(mode)
      assert.equal(engine.messages.length, 1)
      assert.match(flow.status().error, /may not have been sent/)
      assert.equal(flow.readDraft(), 'Check the failing test')

      // A later change to the next model must not alter the message being resolved.
      engine.emit({
        kind: 'sessionChanged',
        session: { ...session, nextModelSelection: { ...selection, model: 'model-b' } }
      })
      await flow.send(mode)
      assert.equal(engine.messages.length, 1)
      assert.equal(engine.dispatched.length, 2)
      assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
      assert.equal(flow.status().error, undefined)
      assert.equal(flow.readDraft(), '')
    } finally {
      close()
    }
  })
}

/** A webview store that outlives the renderer, as localStorage does across a reload. */
function keepStorage(t, reject) {
  const values = new Map()
  const localStorage = {
    get length() {
      return values.size
    },
    key: (index) => [...values.keys()][index] ?? null,
    getItem: (key) => values.get(key) ?? null,
    setItem(key, value) {
      if (reject?.(key)) throw new Error('quota exceeded')
      values.set(key, String(value))
    },
    removeItem: (key) => void values.delete(key)
  }
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { localStorage } })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else delete globalThis.window
  })
  return values
}

for (const mode of /** @type {ComposerSendMode[]} */ (['send', 'queue', 'steer'])) {
  for (const reply of ['lost', 'outstanding']) {
    test(`a ${mode} whose reply was ${reply} when the renderer reloaded is delivered once`, async (t) => {
      const values = keepStorage(t)
      const engine = startEngine({ sessions: [session] })
      // Only the first dispatch loses or holds its reply, so a resend under a new id finishes.
      const firstDispatch = () => engine.dispatched.length === 1
      if (reply === 'lost') engine.loseReply = firstDispatch
      else engine.holdReply = firstDispatch
      const context = () => ({ target, turnId: 't1', block: mode === 'send' ? undefined : { kind: 'turn-working' } })
      const first = await composerFor(engine, context)
      first.flow.setDraft('Check the failing test')
      const sending = first.flow.send(mode, 't1')
      await setImmediate()
      if (reply === 'lost') await sending
      assert.equal(engine.messages.length, 1)
      first.close()

      // The reloaded renderer restores the draft, and with it the command id it was sent under.
      connectTransport(engine)
      const second = await composerFor(engine, context)
      try {
        assert.equal(second.flow.readDraft(), 'Check the failing test')
        await second.flow.send(mode, 't1')
        assert.equal(engine.messages.length, 1)
        assert.equal(engine.dispatched.length, 2)
        assert.equal(engine.dispatched[1].commandId, engine.dispatched[0].commandId)
        assert.equal(second.flow.status().error, undefined)
        assert.equal(second.flow.readDraft(), '')
        assert.deepEqual(
          [...values.keys()].filter((key) => key.startsWith('sphyrna.composerPending')),
          []
        )
      } finally {
        second.close()
      }
    })
  }
}

// After the first dispatch the engine may be steering that very message, or the catalog
// may be checking, so work control could not build the command again; the saved one is sent.
for (const [mode, change] of /** @type {const} */ ([
  ['steer', 'the engine is submitting the steer'],
  ['queue', 'the model catalog is checking']
])) {
  test(`a ${mode} sent before a reload while ${change} is delivered once`, async (t) => {
    const values = keepStorage(t)
    const engine = startEngine({ sessions: [session] })
    engine.holdReply = () => engine.dispatched.length === 1
    const context = () => ({ target, turnId: 't1', block: { kind: 'turn-working' } })
    const first = await composerFor(engine, context)
    first.flow.setDraft('Check the failing test')
    void first.flow.send(mode, 't1')
    await setImmediate()
    assert.equal(engine.messages.length, 1)
    first.close()

    if (mode === 'steer')
      engine.snapshot.sessions = [
        {
          ...session,
          latestSteer: {
            commandId: engine.dispatched[0].commandId,
            queueMessageId: null,
            turnId: 't1',
            itemId: null,
            text: 'Check the failing test',
            status: 'submitting',
            reason: null
          }
        }
      ]
    else engine.snapshot.providerChecks = [{ ...check('default', 'Codex'), checking: true }, check('other', 'Claude')]
    connectTransport(engine)
    const second = await composerFor(engine, context)
    try {
      await second.flow.send(mode, 't1')
      assert.equal(engine.dispatched.length, 2)
      assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
      assert.equal(engine.messages.length, 1)
      assert.equal(second.flow.status().error, undefined)
      assert.equal(second.flow.readDraft(), '')
      assert.deepEqual(
        [...values.keys()].filter((key) => key.startsWith('sphyrna.composerPending')),
        []
      )
    } finally {
      second.close()
    }
  })
}

test('words typed while a send reply is lost resolve the original before sending them', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_, attempt) => attempt === 1
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('Check the failing test')
    const sending = flow.send()
    flow.setDraft('Check the failing test and run lint')
    await sending
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.dispatched.length, 1)
    assert.match(flow.status().error, /may not have been sent/)
    assert.equal(flow.readDraft(), 'Check the failing test and run lint')
    assert.equal(flow.retryPrimaryMode(), 'send')

    // Enter resolves the uncertain original by its command id and keeps the typed words.
    await flow.send(flow.retryPrimaryMode())
    assert.equal(engine.dispatched.length, 2)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(flow.readDraft(), 'and run lint')
    assert.equal(flow.status().error, undefined)

    engine.loseReply = () => false
    await flow.send()
    assert.equal(engine.messages.length, 2)
    assert.equal(engine.messages[1].kind, 'sendMessage')
    assert.equal(engine.messages[1].text, 'and run lint')
    assert.equal(flow.readDraft(), '')
  } finally {
    close()
  }
})

test('an edited draft restored after a reload is a new message', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_command, attempt) => attempt === 1
  const first = await composerFor(engine, () => ({ target }))
  first.flow.setDraft('Fix the typo')
  await first.flow.send()
  first.close()

  connectTransport(engine)
  const second = await composerFor(engine, () => ({ target }))
  try {
    second.flow.setDraft('Fix the typo, please')
    await second.flow.send()
    assert.equal(engine.messages.length, 2)
    assert.notEqual(engine.messages[1].commandId, engine.messages[0].commandId)
  } finally {
    second.close()
  }
})

test('choosing another action after an unconfirmed steer sends that action, never the old steer', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.unreachable = (command, attempt) => command.kind === 'steerTurn' && attempt === 1
  /** @type {ComposerSendMode[]} */
  const started = []
  const { flow, close } = await composerFor(engine, () => ({
    target,
    turnId: 't1',
    block: { kind: 'turn-working' },
    beforeSend: (/** @type {ComposerSendMode} */ mode) => started.push(mode)
  }))
  try {
    flow.setDraft('Run the slow tests too')
    await flow.send('steer')
    assert.match(flow.status().error, /may not have been sent/)
    assert.equal(engine.messages.length, 0)

    // The same words, but the user now chooses Queue: a new queued message with its own id.
    await flow.send('queue')
    assert.deepEqual(
      engine.dispatched.map((command) => command.kind),
      ['steerTurn', 'queueMessage']
    )
    assert.notEqual(engine.dispatched[1].commandId, engine.dispatched[0].commandId)
    assert.deepEqual(
      engine.messages.map((command) => command.kind),
      ['queueMessage']
    )
    assert.equal(flow.readDraft(), '')
    // The controller learns which action started, so only a send or steer moves the view.
    assert.deepEqual(started, ['steer', 'queue'])
  } finally {
    close()
  }
})

test('a refused Queue keeps the unresolved Steer receipt for the same draft and Turn', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (command, attempt) => command.kind === 'steerTurn' && attempt === 1
  engine.refuse = (command) => (command.kind === 'queueMessage' ? 'Queue is unavailable.' : undefined)
  const { flow, close } = await composerFor(engine, () => ({ target, turnId: 't1', block: { kind: 'turn-working' } }))
  try {
    flow.setDraft('Check the failing test')
    await flow.send('steer', 't1')
    await flow.send('queue')
    assert.equal(flow.status().error, 'Queue is unavailable.')

    await flow.send('steer', 't1')
    assert.deepEqual(engine.dispatched[2], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(flow.readDraft(), '')
  } finally {
    close()
  }
})

test('the latest unresolved primary action stays first across live mode changes', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_command, attempt) => attempt === 1
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('Resolve the latest receipt')
    await flow.send('send')
    await flow.send('queue')
    assert.deepEqual(
      engine.messages.map((message) => message.kind),
      ['sendMessage', 'queueMessage']
    )
    assert.equal(flow.retryPrimaryMode(), 'queue')

    await flow.send(flow.retryPrimaryMode())
    assert.deepEqual(engine.dispatched[2], engine.dispatched[1])
    assert.equal(engine.messages.length, 2)
  } finally {
    close()
  }
})

test('an attached message whose reply was lost keeps its attachments until the resend is accepted', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (command, attempt) => attempt === 1
  const { source, flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('See the notes')
    flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await setImmediate()
    await flow.send()
    assert.match(flow.status().error, /may not have been sent/)
    assert.equal(source.attachments.draft(target).length, 1)

    await flow.send()
    assert.equal(engine.messages.length, 1)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.deepEqual(engine.dispatched[0].attachmentIds, ['host-notes.txt'])
    assert.equal(source.attachments.draft(target).length, 0)
    assert.equal(flow.readDraft(), '')
  } finally {
    close()
  }
})

test('a refusal and then a successful send leave one message; deliberate repeats and edits are new messages', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.refuse = () => (engine.dispatched.length === 1 ? 'The provider is updating.' : undefined)
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('Same words')
    await flow.send()
    assert.equal(flow.status().error, 'The provider is updating.')
    assert.equal(flow.readDraft(), 'Same words')
    // The engine saved the refusal under the first command id, so this Send needs a new one.
    await flow.send()
    assert.equal(engine.messages.length, 1)
    assert.notEqual(engine.dispatched[1].commandId, engine.dispatched[0].commandId)
    assert.equal(flow.readDraft(), '')

    flow.setDraft('Same words')
    await flow.send()
    assert.equal(engine.messages.length, 2)

    engine.loseReply = (command, attempt) => attempt === 1
    flow.setDraft('Fix the typo')
    await flow.send()
    assert.match(flow.status().error, /may not have been sent/)
    flow.setDraft('Fix the typo, please')
    await flow.send()
    assert.equal(engine.messages.length, 4)
    assert.equal(engine.messages[3].text, 'Fix the typo, please')
    assert.notEqual(engine.messages[3].commandId, engine.messages[2].commandId)
  } finally {
    close()
  }
})

async function controllerFor() {
  const source = createRealSessionSource()
  const controller = new SessionController(source, { chooseWorkspace: async () => null })
  await setImmediate()
  return {
    source,
    controller,
    close() {
      controller.close()
      disconnectTransport()
    }
  }
}

test('switching project in New session keeps the typed draft and attachments intact, and normal text pastes stay inline', async () => {
  startEngine({ draft: setup('/a', 'first') })
  const { source, controller, close } = await controllerFor()
  const draftTarget = { kind: /** @type {const} */ ('draft'), id: 'new' }
  try {
    controller.setDraft('Plan the release')
    controller.composer.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await setImmediate()
    assert.deepEqual(
      source.attachments.draft(draftTarget).map((item) => [item.name, item.status]),
      [['notes.txt', 'ready']]
    )

    await controller.chooseTarget('/b', null)
    assert.equal(controller.composer.readDraft(), 'Plan the release')
    assert.deepEqual(
      source.attachments.draft(draftTarget).map((item) => [item.name, item.status]),
      [['notes.txt', 'ready']]
    )

    // 40 KiB stays inline in the composer; only very large pastes (> 100 KiB) become attachments.
    assert.equal(controller.composer.pasteText('a'.repeat(40 * 1024)), false)
    assert.equal(controller.composer.pasteText('b'.repeat(110 * 1024)), true)
    await setImmediate()
    assert.deepEqual(
      source.attachments.draft(draftTarget).map((item) => item.name),
      ['notes.txt', 'pasted-text.txt']
    )
  } finally {
    close()
  }
})

test('a first message that never reached the host cannot start a Session with the provider chosen since', async () => {
  const engine = startEngine({ draft: setup('/a', 'first') })
  const firstStart = (command) => engine.dispatched.find((sent) => sent.kind === 'startSession') === command
  engine.unreachable = (command, attempt) => firstStart(command) && attempt === 1
  const { source, controller, close } = await controllerFor()
  try {
    controller.setDraft('Plan the release')
    await controller.send()
    assert.equal(engine.messages.length, 0)
    assert.match(controller.composer.status().error, /may not have been sent/)

    await source.providers.select('other', 'choose-other')
    await setImmediate()
    assert.equal(controller.composer.readDraft(), 'Plan the release')
    await controller.send()
    const starts = engine.dispatched.filter((command) => command.kind === 'startSession')
    assert.equal(starts.length, 2)
    assert.deepEqual(starts[1], starts[0])
    assert.equal(engine.messages.length, 0)
    assert.match(controller.composer.status().error, /draft changed/)
    assert.equal(controller.composer.readDraft(), 'Plan the release')

    // Only a deliberate new Send uses the provider the user chose.
    await controller.send()
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.messages[0].providerInstance, 'other')
    assert.notEqual(engine.messages[0].commandId, starts[0].commandId)
  } finally {
    close()
  }
})

const review = {
  path: 'src/[draft] #1.ts',
  layer: 'unstaged',
  sectionIndex: 1,
  label: '−11–+11',
  diff: '@@ -11,1 +11,1 @@\n-old\n+new  ',
  comment: 'Keep this literal\n```\n</review_comment>'
}

test('quotes preserve the draft and independent notes across reload, editing and dispatch', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  const context = () => ({ target })
  const first = await composerFor(engine, context)
  const quote = { quote: 'First line\nSecond line', comment: 'One' }
  try {
    first.flow.setDraft('Keep my text')
    assert.ok(first.flow.addComment(target.id, quote))
    assert.ok(first.flow.addComment(target.id, { ...quote, comment: 'Two' }))
    assert.ok(first.flow.addComment(target.id, { quote: 'Unused', comment: '' }))
    const [original] = first.flow.readComments()
    assert.ok('quote' in original)
    assert.equal(first.flow.editQuote('other', original, 'Wrong session'), false)
    assert.ok(first.flow.editQuote(target.id, original, 'Updated'))
    assert.equal(first.flow.editQuote(target.id, original, 'Stale'), false)
    first.flow.removeComment(2)
    assert.equal(first.flow.readDraft(), 'Keep my text')
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    assert.deepEqual(second.flow.readComments(), [
      { ...quote, comment: 'Updated' },
      { ...quote, comment: 'Two' }
    ])
    await second.flow.send('send')
    assert.equal(engine.messages.length, 1)
    assert.equal(
      engine.messages[0].text,
      'Keep my text\n\n> First line\n> Second line\n\nUpdated\n\n> First line\n> Second line\n\nTwo'
    )
    assert.deepEqual(second.flow.readComments(), [])
  } finally {
    second.close()
  }
})

test('saving an unchanged quote preserves the unconfirmed send retry', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_command, attempt) => attempt === 1
  const context = () => ({ target })
  const { flow, close } = await composerFor(engine, context)
  try {
    flow.setDraft('First')
    assert.ok(flow.addComment(target.id, { quote: 'Passage', comment: 'Note' }))
    await flow.send()
    assert.equal(flow.retryPrimaryMode(), 'send')
    const [original] = flow.readComments()
    assert.ok('quote' in original)
    assert.ok(flow.editQuote(target.id, original, 'Note'))
    assert.equal(flow.retryPrimaryMode(), 'send')
    await flow.send()
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(flow.readDraft(), '')
    assert.deepEqual(flow.readComments(), [])
  } finally {
    close()
  }
  connectTransport(engine)
  const restored = await composerFor(engine, context)
  try {
    assert.equal(restored.flow.readDraft(), undefined)
    assert.deepEqual(restored.flow.readComments(), [])
  } finally {
    restored.close()
  }
})

test('a comment-only Queue survives a lost reply and reload as one exact editable message', async (t) => {
  const values = keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_, attempt) => attempt === 1
  const context = () => ({ target, turnId: 't1', block: { kind: 'turn-working' } })
  const first = await composerFor(engine, context)
  try {
    assert.equal(first.flow.addComment(target.id, review), true)
    await first.flow.send('queue')
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.messages[0].kind, 'queueMessage')
    assert.equal(
      engine.messages[0].text,
      'Review comments\n\n````\nsrc/[draft] #1.ts (unstaged, section 2, −11–+11)\n    Keep this literal\n    ```\n    </review_comment>\n\n@@ -11,1 +11,1 @@\n-old\n+new  \n````'
    )
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    assert.deepEqual(second.flow.readComments(), [review])
    assert.equal(second.flow.retryPrimaryMode(), 'queue')
    await second.flow.send('queue')
    assert.equal(engine.messages.length, 1)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.deepEqual(second.flow.readComments(), [])
    assert.equal(
      [...values.values()].some((value) => value.includes('Keep this literal')),
      false
    )
    second.flow.beginEdit(target.id, { id: 'queued', text: engine.messages[0].text })
    assert.equal(second.flow.editing()?.text, engine.messages[0].text)
  } finally {
    second.close()
  }
})

test('replacing an unconfirmed comment changes the steer without losing text or Skills', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = () => engine.dispatched.length === 1
  const { flow, close } = await composerFor(engine, () => ({ target, turnId: 't1', block: { kind: 'turn-working' } }))
  try {
    flow.setDraft('Check this')
    flow.addComment(target.id, review)
    flow.addSkill({
      providerInstance: 'default',
      workspace: '/w',
      name: 'review',
      source: 'project',
      userInvocationOnly: false
    })
    await flow.send('steer')
    assert.ok(flow.steerRetry('t1'))
    assert.deepEqual(flow.readComments(), [review])
    flow.removeComment(0)
    assert.equal(flow.steerRetry('t1'), undefined)
    assert.equal(flow.addComment(target.id, { ...review, comment: 'Changed note' }), true)
    await flow.send('steer')
    assert.equal(engine.messages.length, 2)
    assert.notEqual(engine.messages[0].commandId, engine.messages[1].commandId)
    assert.match(engine.messages[1].text, /^Check this\n\nReview comments/)
    assert.match(engine.messages[1].text, /Changed note/)
    assert.doesNotMatch(engine.messages[1].text, /Keep this literal/)
    assert.equal(engine.messages[1].skills[0].name, 'review')
    assert.deepEqual(flow.readComments(), [])
    assert.deepEqual(flow.readSkills(), [])
  } finally {
    close()
  }
})

test('reloaded comments ignore invalid snapshots and stay beside attachments through a refusal', async (t) => {
  const values = keepStorage(t)
  const key = 'sphyrna.composerReviewComments.v1:' + JSON.stringify(['session', target.id])
  values.set(key, JSON.stringify([null, { ...review, path: '/outside' }, { ...review, diff: 'bad' }, review]))
  const engine = startEngine({ sessions: [session] })
  engine.refuse = () => (engine.dispatched.length === 1 ? 'Try again' : undefined)
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    assert.deepEqual(flow.readComments(), [review])
    flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await setImmediate()
    await flow.send()
    assert.equal(flow.status().error, 'Try again')
    assert.deepEqual(flow.readComments(), [review])
    await flow.send()
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.messages[0].kind, 'submitAttachedMessage')
    assert.match(engine.messages[0].text, /Keep this literal/)
    assert.deepEqual(engine.messages[0].attachmentIds, ['host-notes.txt'])
    assert.deepEqual(flow.readComments(), [])
    assert.equal(values.has(key), false)
  } finally {
    close()
  }
})

test('a photo Steer retried after reload stays on its original Turn and never sends twice', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_, attempt) => attempt === 1
  const first = await composerFor(engine, () => ({ target, turnId: 't1', block: { kind: 'turn-working' } }))
  try {
    first.flow.files('paste', [new File(['photo'], 'photo.png', { type: 'image/png' })])
    await first.flow.send('steer')
    assert.equal(engine.messages.length, 1)
    assert.deepEqual(engine.messages[0].target, {
      kind: 'steer',
      sessionId: 's1',
      expectedTurnId: 't1',
      expectedProviderInstance: 'default'
    })
    assert.deepEqual(engine.messages[0].attachmentIds, ['host-photo.png'])
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, () => ({ target, turnId: 't2' }))
  try {
    assert.equal(second.flow.restoredAttachmentCount('steer'), 1)
    await second.flow.send('queue')
    assert.equal(engine.dispatched.length, 1)
    await second.flow.send('steer')
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(second.flow.restoredAttachmentCount('steer'), 0)
  } finally {
    second.close()
  }
})

test('an attached comment Queue after a lost receipt and reload repeats the exact command only on request', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_, attempt) => attempt === 1
  const context = () => ({ target, turnId: 't1', block: { kind: 'turn-working' } })
  const first = await composerFor(engine, context)
  try {
    assert.equal(first.flow.addComment(target.id, review), true)
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send('queue')
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.messages[0].target.kind, 'queue')
    assert.deepEqual(engine.messages[0].attachmentIds, ['host-notes.txt'])
    assert.match(engine.messages[0].text, /Keep this literal/)
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, () => ({ target }))
  try {
    assert.equal(engine.dispatched.length, 1)
    assert.deepEqual(second.flow.draftAttachments, [])
    assert.equal(second.flow.restoredAttachmentCount('queue'), 1)
    assert.equal(second.flow.restoredAttachmentCount('send'), 0)
    assert.equal(second.flow.retryPrimaryMode(), 'queue')
    // A stale shortcut delivered after the Turn ended must never drop the files.
    await second.flow.send('send')
    assert.equal(engine.dispatched.length, 1)
    assert.match(second.flow.status().error, /original attachments/)
    await second.flow.send('queue')
    assert.equal(engine.messages.length, 1)
    assert.equal(engine.dispatched.length, 2)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(second.flow.restoredAttachmentCount('queue'), 0)
    assert.deepEqual(second.flow.readComments(), [])
  } finally {
    second.close()
  }
})

test('a refused receipt retry after restart keeps missing attachments from becoming a text-only send', async (t) => {
  const saved = keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.unreachable = () => true
  const context = () => ({ target })
  const first = await composerFor(engine, context)
  try {
    first.flow.setDraft('Review the attached notes')
    assert.equal(first.flow.addComment(target.id, review), true)
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send()
  } finally {
    first.close()
  }

  // The original dispatch never reached the engine. Startup has reclaimed the
  // abandoned host copy, so the exact command is now refused.
  engine.unreachable = () => false
  engine.refuse = (command) =>
    command.kind === 'submitAttachedMessage' && command.commandId === engine.dispatched[0]?.commandId
      ? 'An attachment is missing, not ready, or belongs to another draft.'
      : undefined
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    await second.flow.send()
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    const refusal = second.flow.status().error
    assert.match(refusal, /Reattach the original files/)
    assert.match(refusal, /attachment is missing/)
    assert.deepEqual(second.flow.readComments(), [review])
    await second.flow.send()
    assert.equal(engine.dispatched.length, 2)
    assert.equal(second.flow.status().error, refusal)
    assert.ok([...saved.values()].every((value) => !value.includes('attachment is missing')))
  } finally {
    second.close()
  }
  connectTransport(engine)
  const third = await composerFor(engine, context)
  try {
    assert.equal(third.flow.restoredAttachmentCount('send'), 0)
    assert.match(third.flow.restoredAttachmentRefusal(), /Reattach the original files/)
    await third.flow.send()
    assert.equal(engine.dispatched.length, 2)
    assert.equal(engine.messages.length, 0)
    third.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await third.flow.send()
    assert.equal(engine.messages.length, 1)
    assert.notEqual(engine.messages[0].commandId, engine.dispatched[0].commandId)
    assert.deepEqual(engine.messages[0].attachmentIds, ['host-notes.txt'])
  } finally {
    third.close()
  }
})

test('archived drafts keep their files and Skills until the Session is restored', async () => {
  const engine = startEngine({ sessions: [session] })
  const invoke = engine.invoke
  let preparations = 0
  engine.invoke = async (name, args) => {
    if (name === 'prepare_message_attachment' && ++preparations === 1) throw new Error('Preparation failed')
    return invoke(name, args)
  }
  /** @type {import('../../apps/desktop/src/generated/contracts.ts').SkillSelection} */
  const skill = {
    providerInstance: 'default',
    workspace: '/w',
    name: 'review',
    source: 'project',
    userInvocationOnly: false
  }
  let archived = false
  const { flow, close } = await composerFor(engine, () => ({ target, archived }))
  try {
    flow.setDraft('Review the notes')
    flow.addSkill(skill)
    flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await setImmediate()
    const file = flow.draftAttachments[0]
    assert.equal(file.status, 'error')
    archived = true
    flow.setDraft('Changed while archived')
    flow.removeSkill(skill.name)
    flow.addSkill({ ...skill, name: 'other' })
    flow.retryAttachment(file.id)
    flow.removeAttachment(file.id)
    await setImmediate()
    assert.equal(preparations, 1)
    assert.deepEqual(flow.draftAttachments, [file])
    assert.deepEqual(flow.readSkills(), [skill])
    assert.equal(flow.readDraft(), 'Review the notes')

    archived = false
    flow.retryAttachment(file.id)
    await setImmediate()
    assert.equal(flow.draftAttachments[0].status, 'ready')
    flow.removeAttachment(file.id)
    flow.removeSkill(skill.name)
    await setImmediate()
    assert.deepEqual(flow.draftAttachments, [])
    assert.deepEqual(flow.readSkills(), [])
  } finally {
    close()
  }
})

test('a file paste during Send leaves an uncertain receipt retryable', async () => {
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_command, attempt) => attempt === 1
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('Review the notes')
    flow.addComment(target.id, review)
    // Hold the renderer between dispatch and its lost transport reply.
    const sending = flow.send()
    assert.equal(engine.dispatched.length, 1)
    flow.files('paste', [new File(['later'], 'later.txt', { type: 'text/plain' })])
    assert.match(flow.status().error, /finish before adding attachments/)
    await sending
    assert.deepEqual(flow.draftAttachments, [])
    assert.equal(flow.retryPrimaryMode(), 'send')
    const retrying = flow.send()
    flow.files('paste', [new File(['later'], 'later.txt', { type: 'text/plain' })])
    await retrying
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(flow.status().error, undefined)
    flow.files('paste', [new File(['later'], 'later.txt', { type: 'text/plain' })])
    assert.equal(flow.draftAttachments[0].name, 'later.txt')
  } finally {
    close()
  }
})

test('adding a file supersedes an unresolved fileless Steer when an attached Queue is restored', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.loseReply = (_, attempt) => attempt === 1
  const context = () => ({ target, turnId: 't1', block: { kind: 'turn-working' } })
  const first = await composerFor(engine, context)
  try {
    assert.equal(first.flow.addComment(target.id, review), true)
    await first.flow.send('steer', 't1')
    assert.ok(first.flow.steerRetry('t1'))
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send('queue')
    assert.equal(engine.messages.length, 2)
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    assert.equal(second.flow.steerRetry('t1'), undefined)
    assert.equal(second.flow.restoredAttachmentCount('queue'), 1)
    assert.equal(second.flow.retryPrimaryMode(), 'queue')
    await second.flow.send('queue')
    assert.deepEqual(engine.dispatched[2], engine.dispatched[1])
    assert.equal(engine.messages.length, 2)
  } finally {
    second.close()
  }
})

test('removing an attachment invalidates a pending send even after reload', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.unreachable = () => engine.dispatched.length === 1
  const first = await composerFor(engine, () => ({ target }))
  try {
    first.flow.setDraft('Send notes')
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send()
    assert.equal(first.flow.retryPrimaryMode(), 'send')
    first.flow.removeAttachment(first.flow.draftAttachments[0].id)
    await setImmediate()
    assert.deepEqual(first.flow.draftAttachments, [])
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, () => ({ target }))
  try {
    assert.equal(second.flow.retryPrimaryMode(), undefined)
    assert.equal(second.flow.restoredAttachmentCount('send'), 0)
    await second.flow.send()
    assert.equal(engine.messages[0].kind, 'sendMessage')
    assert.notEqual(engine.dispatched[1].commandId, engine.dispatched[0].commandId)
  } finally {
    second.close()
  }
})

test('comment storage failures keep the draft and block dispatch until receipt storage is available', async (t) => {
  let blocked = 'sphyrna.composerReviewComments'
  keepStorage(t, (key) => key.startsWith(blocked))
  const engine = startEngine({ sessions: [session] })
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    flow.setDraft('Please check')
    assert.equal(flow.addComment(target.id, review), false)
    assert.deepEqual(flow.readComments(), [])
    assert.match(flow.status().error, /save review comments/)
    blocked = 'sphyrna.composerPending'
    assert.equal(flow.addComment(target.id, review), true)
    assert.equal(flow.status().error, undefined)
    await flow.send()
    assert.match(flow.status().error, /not sent.*storage/)
    assert.equal(engine.dispatched.length, 0)
    assert.equal(flow.retryPrimaryMode(), undefined)
    assert.equal(flow.readDraft(), 'Please check')
    assert.deepEqual(flow.readComments(), [review])
    flow.removeComment(0)
    assert.equal(flow.status().error, undefined)
    blocked = 'none'
    assert.equal(flow.addComment(target.id, review), true)
    await flow.send()
    assert.equal(engine.messages.length, 1)
    assert.match(engine.messages[0].text, /Keep this literal/)
    assert.deepEqual(flow.readComments(), [])
  } finally {
    close()
  }
})

test('a webview without draft storage refuses to add a review comment', async (t) => {
  keepStorage(t)
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {} })
  const engine = startEngine({ sessions: [session] })
  const { flow, close } = await composerFor(engine, () => ({ target }))
  try {
    assert.equal(flow.addComment(target.id, review), false)
    assert.deepEqual(flow.readComments(), [])
    assert.match(flow.status().error, /save review comments/)
  } finally {
    close()
  }
})

test('a restored receipt cannot change the action or Session of an attached draft', async (t) => {
  const values = keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  engine.unreachable = () => true
  const first = await composerFor(engine, () => ({ target }))
  try {
    first.flow.setDraft('Check the attached file')
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send()
  } finally {
    first.close()
  }
  const key = 'sphyrna.composerPending.v1:' + JSON.stringify(['session', target.id])
  const [pending] = JSON.parse(values.get(key))
  const command = pending.command
  values.set(
    key,
    JSON.stringify([
      { ...pending, mode: 'queue' },
      { ...pending, command: { ...command, target: { kind: 'session', sessionId: 'other' } } }
    ])
  )
  connectTransport(engine)
  const second = await composerFor(engine, () => ({ target }))
  try {
    assert.equal(second.flow.retryPrimaryMode(), undefined)
    assert.equal(second.flow.queueRetry(), undefined)
    assert.equal(engine.dispatched.length, 1)
    assert.equal(second.flow.readDraft(), 'Check the attached file')
  } finally {
    second.close()
  }
})

test('an accepted fork receipt after reload preserves file intent when the provider refused the fork', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  const decide = engine.decide
  engine.decide = (command) => ({ ...decide(command), turnId: 'opening' })
  engine.loseReply = (_, attempt) => attempt === 1
  const context = () => ({
    target,
    waitForFork: async (turnId) => {
      assert.equal(turnId, 'opening')
      return 'failed-message'
    }
  })
  const first = await composerFor(engine, context)
  try {
    first.flow.setDraft('Read this file')
    first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
    await first.flow.send()
    assert.equal(engine.messages.length, 1)
  } finally {
    first.close()
  }
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    await second.flow.send()
    assert.match(second.flow.restoredAttachmentRefusal(), /Reattach the original files/)
    assert.equal(second.flow.readDraft(), 'Read this file')
    await second.flow.send()
    assert.equal(engine.dispatched.length, 2)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
  } finally {
    second.close()
  }
})

test('a failed opening turn read keeps the original fork command for retry', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  const decide = engine.decide
  engine.decide = (command) => ({ ...decide(command), turnId: 'opening' })
  let unavailable = true
  const { flow, close } = await composerFor(engine, () => ({
    target,
    waitForFork: async () => {
      if (unavailable) throw new Error('Lost connection')
    }
  }))
  try {
    flow.setDraft('Open the fork')
    await flow.send()
    assert.match(flow.status().error ?? '', /Lost connection/)
    assert.equal(flow.readDraft(), 'Open the fork')
    unavailable = false
    await flow.send()
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
    assert.equal(engine.messages.length, 1)
    assert.equal(flow.readDraft(), '')
  } finally {
    close()
  }
})

test('reloading during fork file restoration keeps the attachment on the pending send', async (t) => {
  keepStorage(t)
  const engine = startEngine({ sessions: [session] })
  const decide = engine.decide
  engine.decide = (command) => ({ ...decide(command), turnId: 'opening' })
  const context = () => ({ target, waitForFork: async () => 'failed-message' })
  const first = await composerFor(engine, context)
  let restoring = false
  let release = () => {}
  const held = new Promise((resolve) => {
    release = () => resolve(undefined)
  })
  first.source.attachments.restoreForkFiles = async () => {
    restoring = true
    await held
  }
  first.flow.setDraft('Read this file')
  first.flow.files('paste', [new File(['notes'], 'notes.txt', { type: 'text/plain' })])
  const sending = first.flow.send()
  try {
    await setImmediate()
    assert.ok(restoring)
  } finally {
    first.close()
    release()
    await sending
  }
  connectTransport(engine)
  const second = await composerFor(engine, context)
  try {
    assert.equal(second.flow.restoredAttachmentCount('send'), 1)
    await second.flow.send()
    assert.match(second.flow.restoredAttachmentRefusal(), /Reattach the original files/)
    assert.deepEqual(engine.dispatched[1], engine.dispatched[0])
  } finally {
    second.close()
  }
})
