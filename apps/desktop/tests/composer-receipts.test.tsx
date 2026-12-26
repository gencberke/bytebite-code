import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  CommandReceipt,
  EngineUpdate,
  HistoryItem,
  SessionSummary,
  Snapshot,
  TurnOverview,
  TurnStatus
} from '../src/generated/contracts'

const engineUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type Engine = {
  snapshot: Snapshot
  controls: Map<string, { runtimePresent: boolean }>
  texts: Map<string, string>
  items: Map<string, HistoryItem[]>
  addSession(
    id: string,
    options: { turns: number; status: TurnStatus; summary: Partial<SessionSummary> }
  ): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  invoke(name: string, args: { command?: Command }): Promise<unknown>
  decide(command: Command): string | Partial<CommandReceipt> | undefined
  hold(match: (call: { name: string; args: { command?: Command } }) => boolean): { release(): void }
  handlers: Map<string, (args: unknown) => unknown>
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(
    engine: Engine
  ): Promise<{ controller: SessionController; source: { settingsStore: { load(): Promise<unknown> } }; close(): void }>
  settle(): Promise<void>
  turnOverview(id: string, turnId: string, position: number, status: TurnStatus): TurnOverview
}

// Vite serves the provider marks as URLs.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function withComposer(
  status: TurnStatus,
  run: (view: {
    enter(modified?: boolean): Promise<void>
    click(label: string): Promise<void>
    /** Focuses the control and activates it, as Tab then Enter does. */
    activate(control: HTMLButtonElement): Promise<void>
    hasButton(label: string): boolean
    finishTurn(): Promise<void>
    changeTurn(turnId: string): Promise<void>
    selectSession(id: string): Promise<void>
    updateEngine(update: () => void): Promise<void>
    editDraft(text: string): Promise<void>
    type(text: string): Promise<void>
    key(key: string): Promise<void>
    visible(): string
    hint(): string
    draft(): string
    attempted: Command[]
    accepted: Command[]
  }) => Promise<void>,
  lostReplies = 1,
  settings: Record<string, unknown> = {},
  prepare?: (engine: Engine) => void
) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.matchMedia = (query) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => true
  })
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['KeyboardEvent', window.KeyboardEvent],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', () => 0],
    ['cancelAnimationFrame', () => {}],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionScreen } = await import('../src/screens/session-screen')
    const { isMacPlatform } = await import('../src/lib/platform-keys')
    const { ScriptedEngine, openRealController, settle, turnOverview } = (await import(engineUrl)) as Harness
    const attempted: Command[] = []
    const accepted: Command[] = []
    const receipts = new Map<string, CommandReceipt>()
    const engine = new ScriptedEngine()
    prepare?.(engine)
    const id = 'open'
    let session = engine.addSession(id, { turns: 1, status, summary: { steerableTurnId: 'open-t1' } })
    engine.controls.set(id, { runtimePresent: status === 'working' })
    const publishSession = () => {
      engine.snapshot = {
        ...engine.snapshot,
        sessions: engine.snapshot.sessions.map((row) => (row.id === id ? session : row))
      }
      engine.emit({ kind: 'sessionChanged', session })
    }
    const setSteerableTurn = (turnId: string) => {
      session = { ...session, latestTurnStatus: 'working', steerableTurnId: turnId }
      engine.controls.set(id, { runtimePresent: true })
      publishSession()
    }
    const invoke = engine.invoke.bind(engine)
    // Persist the receipts before losing their replies. The normal scripted engine still
    // publishes the working Turn created by Send, through the real controller and screen.
    engine.invoke = async (name, args) => {
      const command = args?.command
      if (command?.kind !== 'sendMessage' && command?.kind !== 'queueMessage' && command?.kind !== 'steerTurn')
        return invoke(name, args)
      attempted.push(command)
      const previous = receipts.get(command.commandId)
      if (previous) {
        if (attempted.length <= lostReplies) throw new Error('The reply was lost')
        return previous
      }
      const result = (await invoke(name, args)) as CommandReceipt
      const receipt = command.kind === 'steerTurn' ? { ...result, turnId: command.expectedTurnId } : result
      if (command.kind === 'sendMessage' && receipt.turnId) setSteerableTurn(receipt.turnId)
      // As the engine does, an accepted message waits in the Session's queue.
      if (command.kind === 'queueMessage' && receipt.accepted) {
        session = {
          ...session,
          queue: {
            ...session.queue,
            entries: [
              ...session.queue.entries,
              {
                id: `queued-${command.commandId}`,
                text: command.text,
                modelSelection: command.modelSelection,
                runtimeMode: 'Default',
                workModes: null
              }
            ]
          }
        }
        publishSession()
      }
      if (command.kind === 'steerTurn' && receipt.accepted) {
        session = {
          ...session,
          latestSteer: {
            commandId: command.commandId,
            turnId: command.expectedTurnId,
            text: command.text,
            itemId: 'steer-item',
            queueMessageId: null,
            status: 'submitting',
            reason: null
          }
        }
        setSteerableTurn(command.expectedTurnId)
      }
      receipts.set(command.commandId, receipt)
      if (receipt.accepted) accepted.push(command)
      if (attempted.length <= lostReplies) throw new Error('The reply was lost')
      return receipt
    }

    engine.handlers.set('read_settings', () => ({
      sequence: engine.snapshot.sequence,
      settings: Object.entries(settings).map(([key, value]) => ({ key, value }))
    }))
    const app = await openRealController(engine)
    // As at startup, the window reads the saved settings.
    await app.source.settingsStore.load()
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const input = () => container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
    const enter = async (modified = false) => {
      await React.act(async () => {
        input().dispatchEvent(
          new window.KeyboardEvent('keydown', {
            key: 'Enter',
            bubbles: true,
            cancelable: true,
            metaKey: modified && isMacPlatform,
            ctrlKey: modified && !isMacPlatform
          })
        )
        await settle()
      })
    }
    const changeTurn = (turnId: string) =>
      React.act(async () => {
        const active = engine.latestTurn(id)!
        engine.changeTurn({ ...active, status: 'completed' })
        engine.changeTurn(turnOverview(id, turnId, active.position + 1, 'working'))
        setSteerableTurn(turnId)
        await settle()
      })
    const editDraft = (text: string) => React.act(async () => app.controller.setDraft(text))
    // Typing into the box, as the user does, whatever it holds.
    const type = (text: string) =>
      React.act(async () => {
        Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(input(), text)
        input().dispatchEvent(new window.Event('input', { bubbles: true }))
        await settle()
      })
    const key = (name: string) =>
      React.act(async () => {
        input().dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }))
        await settle()
      })
    const button = (label: string) =>
      [...container.querySelectorAll<HTMLButtonElement>('button')].find(
        (button) => (button.getAttribute('aria-label') ?? button.textContent) === label
      )
    const click = (label: string) =>
      React.act(async () => {
        const control = button(label)
        assert.ok(control && !control.disabled, `${label} is available in the composer`)
        control.click()
        await settle()
      })
    try {
      await React.act(async () => {
        root.render(
          <TooltipProvider>
            <SessionScreen controller={app.controller} />
          </TooltipProvider>
        )
        await app.controller.select(id)
        await settle()
        app.controller.setDraft('Check the failing test')
      })
      await run({
        enter,
        click,
        activate: (control) =>
          React.act(async () => {
            control.focus()
            control.click()
            await settle()
          }),
        hasButton: (label) => Boolean(button(label)),
        changeTurn,
        finishTurn: () =>
          React.act(async () => {
            engine.changeTurn({ ...engine.latestTurn(id)!, status: 'completed' })
            engine.controls.set(id, { runtimePresent: false })
            engine.emit({ kind: 'sessionControlChanged', sessionId: id, runtimePresent: false })
            session = {
              ...session,
              latestTurnStatus: 'completed',
              steerableTurnId: undefined,
              latestSteer: { ...session.latestSteer!, status: 'applied' }
            }
            publishSession()
            await settle()
          }),
        selectSession: (sessionId) =>
          React.act(async () => {
            await app.controller.select(sessionId)
            await settle()
          }),
        updateEngine: (update) =>
          React.act(async () => {
            update()
            await settle()
          }),
        editDraft,
        type,
        key,
        visible: () => container.textContent ?? '',
        hint: () => input().placeholder,
        draft: () => input().value,
        attempted,
        accepted
      })
    } finally {
      await React.act(async () => root.unmount())
      app.close()
    }
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
}

test('a Session drop keeps the draft selection, opens by id and queues one reference across a lost receipt', async () => {
  await withComposer(
    'working',
    async ({ enter, click, draft, hasButton, selectSession, type, updateEngine, attempted, accepted }) => {
      const { sessionReferenceDrop } = await import('../src/components/composer/session-reference')
      const input = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
      const drop = () =>
        updateEngine(() => {
          const insert = sessionReferenceDrop(input, 'other')
          assert.ok(insert)
          insert()
        })
      input.setSelectionRange(2, 7, 'backward')
      await drop()
      await drop()
      assert.equal(draft(), 'Check the failing test')
      assert.deepEqual([input.selectionStart, input.selectionEnd, input.selectionDirection], [2, 7, 'backward'])
      await click('Remove session reference Review notes')
      assert.ok(!hasButton('Open session Review notes'))
      await drop()
      await type('Keep all of this.')
      await click('Open session Review notes')
      assert.equal(draft(), '')
      await selectSession('open')
      assert.equal(draft(), 'Keep all of this.')
      assert.ok(hasButton('Remove session reference Review notes'))
      assert.equal(attempted.length, 0)
      await enter()
      await enter()
      assert.equal(accepted.length, 1)
      assert.deepEqual(attempted[1], attempted[0])
      assert.equal(
        accepted[0]?.kind === 'queueMessage' && accepted[0].text,
        'Keep all of this.\n\n[[read_session session_id="other"]]'
      )
      assert.equal(draft(), '')
      assert.ok(hasButton('Open session Review notes'), 'the queued link stays clickable')
    },
    1,
    { 'general.followUpBehavior': 'queue' },
    (engine) => engine.addSession('other', { turns: 1, status: 'completed', summary: { title: 'Review notes' } })
  )
})

test('removing a Session reference while switching keeps the edited draft after a late Queue receipt', async () => {
  let queued: { release(): void }
  let switching: { release(): void }
  await withComposer(
    'working',
    async ({ enter, click, editDraft, draft, hasButton, updateEngine, accepted, selectSession }) => {
      const message = 'Check the failing test'
      await editDraft(message + '\n\n[[read_session session_id="other"]]')
      await enter()
      assert.ok(!hasButton('Remove session reference Review notes'))
      // While the selection is waiting, the previous composer is editable again.
      await click('Open session Review notes')
      await click('Remove session reference Review notes')
      await updateEngine(() => queued.release())
      assert.equal(accepted.length, 1)
      assert.equal(draft(), message)
      await updateEngine(() => switching.release())
      await selectSession('open')
      assert.equal(draft(), message)
      assert.ok(!hasButton('Remove session reference Review notes'))
    },
    0,
    { 'general.followUpBehavior': 'queue' },
    (engine) => {
      engine.addSession('other', { turns: 1, status: 'completed', summary: { title: 'Review notes' } })
      queued = engine.hold(({ args }) => args?.command?.kind === 'queueMessage')
      switching = engine.hold(
        ({ args }) => args?.command?.kind === 'selectSession' && args.command.sessionId === 'other'
      )
    }
  )
})

test('closing a pane during Send keeps a single receipt and leaves the other draft intact', async () => {
  const { ComposerFlow } = await import('../src/app/composer-flow')
  const commands: Command[] = []
  let release!: (receipt: CommandReceipt) => void
  const held = new Promise<CommandReceipt>((resolve) => {
    release = resolve
  })
  const source = {
    commandId: () => 'send-1',
    submit: (command: Command) => {
      commands.push(command)
      return held
    }
  }
  const context = (id: string) => () => ({
    target: { kind: 'session' as const, id },
    beforeSend() {},
    firstMessageAccepted() {}
  })
  const windowFlow = new ComposerFlow(source, context('left'))
  const right = new ComposerFlow(source, context('right'), windowFlow)
  windowFlow.setDraft('Left draft')
  right.setDraft('Right draft')
  const receipt = right.send()
  right.close()
  const reopened = new ComposerFlow(source, context('right'), windowFlow)
  assert.equal(reopened.readDraft(), 'Right draft')
  assert.equal(reopened.status().sending, true)
  const second = reopened.send()
  release({ commandId: 'send-1', sessionId: 'right', accepted: true, projectId: null, turnId: 'turn', error: null })
  await Promise.all([receipt, second])
  right.setDraft('Stale callback')
  await right.send()
  assert.deepEqual(commands, [{ kind: 'sendMessage', commandId: 'send-1', sessionId: 'right', text: 'Right draft' }])
  assert.equal(reopened.status().sending, false)
  assert.equal(reopened.readDraft(), '')
  assert.equal(windowFlow.readDraft(), 'Left draft')
  reopened.close()
  windowFlow.close()
})

test('words typed while a message is being sent stay, and the sent ones leave', async () => {
  const { ComposerFlow } = await import('../src/app/composer-flow')
  let target: { kind: 'session' | 'draft'; id: string } = { kind: 'session', id: 'open' }
  let settle!: (receipt: CommandReceipt) => void
  let sent = 0
  const flow = new ComposerFlow(
    {
      commandId: () => `send-${++sent}`,
      submit: () => new Promise<CommandReceipt>((resolve) => (settle = resolve))
    },
    () => ({ target, beforeSend() {}, firstMessageAccepted() {} })
  )
  const send = async (first: string, whileSending: string, accepted = true) => {
    flow.setDraft(first)
    const receipt = flow.send()
    flow.setDraft(whileSending)
    const sessionId = target.kind === 'session' ? target.id : 'started'
    settle({
      commandId: `send-${sent}`,
      sessionId,
      accepted,
      projectId: null,
      turnId: 'turn',
      error: accepted ? null : 'Refused'
    })
    await receipt
    return flow.readDraft()
  }
  const link = '[[read_session session_id="other"]]'
  assert.equal(await send('First.', 'First. And a second thought'), 'And a second thought')
  assert.equal(await send(`First.\n\n${link}`, `First. More\n\n${link}`), 'More', 'the sent link is not sent twice')
  assert.equal(await send('First.', 'Fist. Edited'), 'Fist. Edited', 'an edited message is a new one')
  assert.equal(await send('Run test', 'Run tests'), 'Run tests', 'finishing a word is an edit')
  assert.equal(await send('List:', 'List:\n\n  one\n  two'), '  one\n  two', 'indentation stays')
  assert.equal(await send('First.', 'First. More', false), 'First. More', 'a refused message is still unsent')

  target = { kind: 'session', id: 'started' }
  flow.setDraft('Already here')
  target = { kind: 'draft', id: 'new' }
  assert.equal(await send('Start.', 'Start. Then this'), '', 'New session is empty again')
  target = { kind: 'session', id: 'started' }
  assert.equal(flow.readDraft(), 'Already here\n\nThen this', 'the words join the draft of the Session they are for')
  flow.close()
})

/** Publishes the open Session's only Turn with a message whose preview is cut short. */
function longMessage(engine: Engine, text: string, patch: Partial<TurnOverview> = {}) {
  const turn = engine.latestTurn('open')!
  const message = turn.userMessage!
  engine.texts.set(message.text.textRef.id, text)
  engine.changeTurn({
    ...turn,
    ...patch,
    userMessage: {
      ...message,
      text: { ...message.text, preview: text.slice(0, 512), complete: false, byteLength: String(text.length) }
    }
  })
}
const failure = (turn: TurnOverview) => ({
  status: 'failed' as const,
  error: { ...turn.modelId, preview: 'The connection dropped.', complete: true }
})
// Two reads long, so the parts must join.
const longText = 'Check every payout. '.repeat(5000).trim()

test('a stopped message too long for its preview comes back whole', async () => {
  let engine!: Engine
  await withComposer(
    'interrupted',
    async ({ updateEngine, editDraft, click, key, draft }) => {
      await updateEngine(() => longMessage(engine, longText))
      await editDraft('')
      await click(' Edit stopped message')
      assert.equal(draft(), longText)
      await editDraft('')
      await key('ArrowUp')
      assert.equal(draft(), longText)
    },
    0,
    {},
    (value) => (engine = value)
  )
})

test('Try again sends a failed message whole, keeps the draft and repeats one command after a lost reply', async () => {
  let engine!: Engine
  await withComposer(
    'failed',
    async ({ updateEngine, click, draft, visible, hasButton, attempted, accepted }) => {
      await updateEngine(() => longMessage(engine, longText, failure(engine.latestTurn('open')!)))
      assert.ok(hasButton('Try again'))
      // The reply is lost and the engine has not published the new Turn yet.
      const change = engine.changeTurn.bind(engine)
      engine.changeTurn = () => {}
      await click('Try again')
      assert.match(visible(), /may not have been sent/)
      engine.changeTurn = change
      await click('Try again')
      assert.equal(attempted.length, 2)
      assert.deepEqual(attempted[1], attempted[0])
      assert.equal(accepted.length, 1)
      assert.equal(accepted[0]?.kind === 'sendMessage' && accepted[0].text, longText)
      assert.equal(draft(), 'Check the failing test')
      assert.doesNotMatch(visible(), /may not have been sent/)
    },
    1,
    {},
    (value) => (engine = value)
  )
})

test('a lost Try again reply says nothing more once its Turn arrives', async () => {
  let engine!: Engine
  await withComposer(
    'failed',
    async ({ updateEngine, click, visible, hasButton, accepted }) => {
      const failed = engine.latestTurn('open')!
      const skill = {
        name: 'review',
        path: '/skills/review',
        providerInstance: 'default',
        workspace: '/workspace',
        source: 'user' as const,
        userInvocationOnly: false
      }
      await updateEngine(() =>
        engine.changeTurn({ ...failed, ...failure(failed), userMessage: { ...failed.userMessage!, skills: [skill] } })
      )
      const change = engine.changeTurn.bind(engine)
      let arrived: TurnOverview | undefined
      engine.changeTurn = (turn) => (arrived = turn)
      const invoke = engine.invoke
      let sent: Command | undefined
      engine.invoke = async (name, args) => {
        if (args?.command?.kind !== 'submitAttachedMessage') return invoke(name, args)
        sent = args.command
        throw new Error('The reply was lost')
      }
      await click('Try again')
      assert.ok(sent?.kind === 'submitAttachedMessage')
      assert.deepEqual([sent.skills, sent.attachmentIds], [[skill], []], 'its Skills go with it')
      assert.match(visible(), /may not have been sent/)
      await updateEngine(() =>
        change(arrived ?? { ...failed, id: 'open-t2', position: failed.position + 1, status: 'working' })
      )
      assert.doesNotMatch(visible(), /may not have been sent/)
      assert.equal(hasButton('Try again'), false)
      assert.equal(accepted.length, 0)
    },
    0,
    {},
    (value) => (engine = value)
  )
})

test('files of the last message come back to the box, or go with Try again without touching it', async () => {
  let engine!: Engine
  await withComposer(
    'failed',
    async ({ updateEngine, editDraft, click, key, draft, hasButton }) => {
      const failed = engine.latestTurn('open')!
      const file = { id: 'a', name: 'notes.txt', kind: 'text' as const, mimeType: 'text/plain', sizeBytes: 5 }
      const message = { ...failed.userMessage!, attachments: [file] }
      engine.items.set(failed.id, [message])
      await updateEngine(() => engine.changeTurn({ ...failed, ...failure(failed), userMessage: message }))
      const invoke = engine.invoke
      const sent: Command[] = []
      engine.invoke = async (name, args) => {
        if (args?.command?.kind !== 'submitAttachedMessage') return invoke(name, args)
        sent.push(args.command)
        return {
          commandId: args.command.commandId,
          sessionId: 'open',
          accepted: false,
          projectId: null,
          turnId: null,
          error: 'Refused'
        }
      }
      await click('Try again')
      const [command] = sent
      assert.deepEqual(command?.kind === 'submitAttachedMessage' && command.attachmentIds, ['retry-a'])
      assert.equal(draft(), 'Check the failing test')
      assert.equal(hasButton('Remove notes.txt'), false, 'the draft takes no file from it')

      await key('ArrowUp')
      assert.equal(hasButton('Remove notes.txt'), false, 'a written draft is never replaced')
      await editDraft('')
      await key('ArrowUp')
      assert.equal(draft(), message.text.preview)
      assert.ok(hasButton('Remove notes.txt'))
      await editDraft('')
      await key('ArrowUp')
      assert.equal(draft(), '', 'nor is a draft that holds a file')
    },
    0,
    {},
    (value) => (engine = value)
  )
})

test('Try again survives leaving its Session, and a lost try gives up its copies to the next message', async () => {
  let engine!: Engine
  await withComposer(
    'failed',
    async ({ updateEngine, click, selectSession, enter }) => {
      const failed = engine.latestTurn('open')!
      const file = { id: 'a', name: 'notes.txt', kind: 'text' as const, mimeType: 'text/plain', sizeBytes: 5 }
      const message = { ...failed.userMessage!, attachments: [file] }
      engine.items.set(failed.id, [message])
      await updateEngine(() => engine.changeTurn({ ...failed, ...failure(failed), userMessage: message }))
      const invoke = engine.invoke
      const sent: Command[] = []
      const removed: unknown[] = []
      engine.invoke = async (name, args) => {
        if (name === 'remove_draft_attachment') removed.push(args)
        if (args?.command?.kind !== 'submitAttachedMessage') return invoke(name, args)
        sent.push(args.command)
        throw new Error('The reply was lost')
      }
      const copying = engine.hold((call) => call.name === 'prepare_message_attachment')
      await click('Try again')
      await selectSession('other')
      await updateEngine(() => copying.release())
      assert.equal(sent.length, 1, 'the message goes to the Session it was tried in')
      assert.deepEqual(removed, [], 'its copies stay while the same command can be repeated')

      await selectSession('open')
      await enter()
      assert.equal(removed.length, 1)
    },
    0,
    {},
    (value) => {
      engine = value
      engine.addSession('other', { turns: 1, status: 'completed', summary: {} })
    }
  )
})

test('an empty box with a review comment still takes the last message', async () => {
  const { ComposerFlow } = await import('../src/app/composer-flow')
  const target = { kind: 'session' as const, id: 'commented' }
  const flow = new ComposerFlow({ commandId: () => 'id', submit: () => Promise.reject(new Error('unused')) }, () => ({
    target,
    beforeSend() {},
    firstMessageAccepted() {}
  }))
  assert.ok(flow.addComment('commented', { quote: 'A reply', comment: 'Why?' }))
  flow.restoreSent({ sessionId: 'commented' } as HistoryItem, 'Bring this back')
  assert.equal(flow.readDraft(), 'Bring this back')
  assert.equal(flow.readComments().length, 1)
  flow.close()
})

test('Try again is offered only when the same message can be sent', async () => {
  let engine!: Engine
  await withComposer(
    'failed',
    async ({ updateEngine, hasButton }) => {
      const failed = { ...engine.latestTurn('open')!, ...failure(engine.latestTurn('open')!) }
      const offered = async (turn: TurnOverview) => {
        await updateEngine(() => engine.changeTurn(turn))
        return hasButton('Try again')
      }
      assert.equal(await offered(failed), true)
      const message = failed.userMessage!
      assert.equal(await offered({ ...failed, userMessage: { ...message, senderSessionId: 'other' } }), false)
      assert.equal(await offered({ ...failed, status: 'interrupted' }), false)
      assert.equal(await offered(failed), true)
    },
    0,
    {},
    (value) => (engine = value)
  )
})

test('a stop names lost text only when some was lost, and days part the conversation', async () => {
  let engine!: Engine
  await withComposer(
    'interrupted',
    async ({ updateEngine, visible }) => {
      const turn = engine.latestTurn('open')!
      const lost = /Unfinished message content was not saved/
      const days = () => [...document.querySelectorAll('[data-slot="day-line"]')].map((line) => line.textContent)
      const now = new Date()
      const at = (daysAgo: number) =>
        new Date(now.getFullYear(), now.getMonth(), now.getDate() - daysAgo, 0, 0, 1).getTime()
      const publish = (daysAgo: number, unsaved: boolean) =>
        updateEngine(() =>
          engine.changeTurn({
            ...turn,
            startedAtMs: at(daysAgo),
            settledAtMs: at(daysAgo) + 4_503_000,
            hasUnfinishedContent: unsaved,
            hasUnfinishedMessageContent: unsaved
          })
        )
      await publish(0, false)
      assert.doesNotMatch(visible(), /not saved|Unfinished/)
      assert.match(visible(), /Interrupted after 1h 15m/)
      assert.deepEqual(days(), [], 'a conversation of today needs no date')
      await publish(1, true)
      assert.match(visible(), lost)
      await updateEngine(() =>
        engine.changeTurn({
          ...turn,
          id: 'open-t2',
          position: turn.position + 1,
          startedAtMs: at(0),
          settledAtMs: at(0)
        })
      )
      assert.deepEqual(days(), ['Yesterday', 'Today'])
    },
    0,
    {},
    (value) => (engine = value)
  )
})

for (const followUp of ['queue', 'steer']) {
  test(`a second Enter resolves Send after its committed Turn starts working with ${followUp} preferred`, async () => {
    await withComposer(
      'completed',
      async ({ enter, visible, draft, attempted, accepted }) => {
        await enter()
        assert.match(visible(), /may not have been sent/)
        assert.equal(draft(), 'Check the failing test')

        await enter()
        assert.deepEqual(
          attempted.map((command) => command.kind),
          ['sendMessage', 'sendMessage']
        )
        assert.deepEqual(attempted[1], attempted[0])
        assert.equal(accepted.length, 1)
        assert.equal(draft(), '')
      },
      1,
      { 'general.followUpBehavior': followUp }
    )
  })
}

test('ordinary Enter queues an edited draft after an unconfirmed Send', async () => {
  await withComposer('completed', async ({ enter, click, editDraft, attempted, accepted }) => {
    await click('Send')
    await editDraft('Queue this follow-up.')
    await enter()
    assert.deepEqual(
      attempted.map((command) => command.kind),
      ['sendMessage', 'queueMessage']
    )
    assert.notEqual(attempted[1]?.commandId, attempted[0]?.commandId)
    assert.equal(accepted[1]?.kind === 'queueMessage' && accepted[1].text, 'Queue this follow-up.')
    assert.equal(accepted.length, 2)
  })
})

test('two lost receipts keep the original working controls and Enter retries the same Send twice', async () => {
  await withComposer(
    'completed',
    async ({ enter, hasButton, draft, attempted, accepted }) => {
      await enter()
      assert.equal(hasButton('Stop the agent'), true)
      assert.equal(hasButton('Send'), false)
      for (const label of ['Retry', 'Queue as new', 'Send as new']) assert.equal(hasButton(label), false)
      await enter()
      assert.equal(draft(), 'Check the failing test')
      await enter()
      assert.deepEqual(attempted, [attempted[0], attempted[0], attempted[0]])
      assert.equal(accepted.length, 1)
      assert.equal(draft(), '')
    },
    2
  )
})

test('Enter after a lost primary Steer receipt and settlement never starts a new Send', async () => {
  await withComposer(
    'working',
    async ({ enter, finishTurn, attempted, accepted, draft }) => {
      await enter()
      assert.equal(attempted[0]?.kind, 'steerTurn')
      await finishTurn()
      await enter()
      assert.deepEqual(attempted[1], attempted[0])
      assert.equal(accepted.length, 1)
      assert.equal(draft(), '')
    },
    1,
    { 'general.followUpBehavior': 'steer' }
  )
})

test('Mod+Enter after settlement resolves the original alternate Steer', async () => {
  await withComposer('working', async ({ enter, finishTurn, attempted, accepted, draft }) => {
    await enter(true)
    await finishTurn()
    await enter(true)
    assert.equal(attempted[0]?.kind, 'steerTurn')
    assert.deepEqual(attempted[1], attempted[0])
    assert.equal(accepted.length, 1)
    assert.equal(draft(), '')
  })
})

test('Mod+Enter sends a new Steer to the current Turn after an older Steer reply was lost', async () => {
  await withComposer('working', async ({ enter, changeTurn, draft, attempted, accepted }) => {
    await enter(true)
    await changeTurn('open-t2')
    await enter(true)

    assert.deepEqual(
      attempted.map((command) => command.kind === 'steerTurn' && command.expectedTurnId),
      ['open-t1', 'open-t2']
    )
    assert.notEqual(attempted[1]?.commandId, attempted[0]?.commandId)
    assert.equal(accepted.length, 2)
    assert.equal(draft(), '')
  })
})

test('Mod+Enter still retries the Steer receipt while the same Turn is submitting it', async () => {
  await withComposer('working', async ({ enter, draft, attempted, accepted }) => {
    await enter(true)
    await enter(true)
    assert.equal(attempted[0]?.kind, 'steerTurn')
    assert.deepEqual(attempted[1], attempted[0])
    assert.equal(accepted.length, 1)
    assert.equal(draft(), '')
  })
})

test('the same Turn can retry a missing Steer receipt during a model catalog check', async () => {
  await withComposer(
    'working',
    async ({ enter, draft, attempted, accepted }) => {
      await enter(true)
      assert.equal(draft(), 'Check the failing test')
      await enter(true)
      assert.deepEqual(attempted, [attempted[0], attempted[0]])
      assert.equal(attempted[0]?.kind, 'steerTurn')
      assert.equal(accepted.length, 1)
      assert.equal(draft(), '')
    },
    1,
    {},
    (engine) => {
      engine.snapshot = {
        ...engine.snapshot,
        providerChecks: engine.snapshot.providerChecks.map((check) => ({ ...check, checking: true }))
      }
    }
  )
})

test('Stop immediately hides tray Steer and queues drafts while its refusal is held', async () => {
  let held: { release(): void }
  await withComposer(
    'working',
    async ({ enter, click, selectSession, updateEngine, type, visible, hint, draft, hasButton, attempted }) => {
      await enter(true)
      assert.equal(hasButton('Steer'), true)
      await click('Stop the agent')
      assert.equal(hasButton('Stopping…'), true)
      assert.match(hint(), /Resume/)
      const stoppingTrayHasSteer = hasButton('Steer')
      assert.equal(hasButton('Edit in the composer'), true)

      await selectSession('other')
      assert.equal(hasButton('Stop the agent'), true, 'a Stop only affects its own Session')
      assert.equal(hasButton('Stopping…'), false)
      await selectSession('open')
      assert.equal(hasButton('Stopping…'), true)
      await type('Follow-up during Stop')
      assert.equal(draft(), 'Follow-up during Stop', 'the stopping composer remains editable')
      await enter()
      assert.deepEqual(
        { stoppingTrayHasSteer, kinds: attempted.map((command) => command.kind) },
        { stoppingTrayHasSteer: false, kinds: ['queueMessage', 'queueMessage'] }
      )
      assert.deepEqual(
        attempted.map((command) => command.kind === 'queueMessage' && command.stoppingTurnId),
        [undefined, 'open-t1'],
        'only Queue submitted from the Stopping view needs to wait for Resume'
      )
      assert.equal(draft(), '')

      await updateEngine(() => held.release())
      assert.match(visible(), /Stop was refused/)
      assert.equal(hasButton('Stop the agent'), true)
      assert.equal(hasButton('Steer'), true, 'a refused Stop restores tray steering')
      await type('New guidance')
      await enter()
      assert.equal(attempted.at(-1)?.kind, 'steerTurn')
    },
    0,
    { 'general.followUpBehavior': 'steer' },
    (engine) => {
      engine.addSession('other', { turns: 1, status: 'working', summary: { steerableTurnId: 'other-t1' } })
      engine.decide = (command) => (command.kind === 'interrupt' ? 'Stop was refused.' : undefined)
      held = engine.hold(({ args }) => args?.command?.kind === 'interrupt')
    }
  )
})

test('a pre-Stop Queue with a lost receipt waits for Stop without changing its command', async () => {
  let held: { release(): void }
  await withComposer(
    'working',
    async ({ enter, click, updateEngine, visible, draft, attempted, accepted }) => {
      await enter(true)
      assert.match(visible(), /may not have been sent/)
      assert.equal(attempted[0]?.kind, 'queueMessage')
      await click('Stop the agent')
      await enter(true)
      assert.equal(attempted.length, 1, 'no unstamped old command may race Stop cleanup')
      assert.equal(draft(), 'Check the failing test')
      assert.match(visible(), /Wait for Stop to settle before retrying Queue/)
      await updateEngine(() => held.release())
      await enter(true)
      assert.deepEqual(attempted, [attempted[0], attempted[0]])
      assert.equal(accepted.length, 1)
      assert.equal(draft(), '')
    },
    1,
    { 'general.followUpBehavior': 'steer' },
    (engine) => {
      engine.decide = (command) => (command.kind === 'interrupt' ? 'Stop was refused.' : undefined)
      held = engine.hold(({ args }) => args?.command?.kind === 'interrupt')
    }
  )
})

test('Stop keeps an uncertain Steer draft until its original shortcut can retry the same command', async (t) => {
  let held: { release(): void }
  await withComposer(
    'working',
    async ({ enter, click, updateEngine, visible, draft, hasButton, attempted, accepted }) => {
      await enter()
      assert.match(visible(), /may not have been sent/)
      t.mock.timers.enable({ apis: ['setTimeout'] })
      await click('Stop the agent')
      assert.equal(hasButton('Stopping…'), true)
      await enter()
      assert.equal(attempted.length, 1, 'the Steer shortcut sends nothing while Stop is pending')
      assert.equal(draft(), 'Check the failing test')
      assert.match(visible(), /Wait for Stop to settle before steering/)

      await updateEngine(() => t.mock.timers.tick(5000))
      assert.equal(hasButton('Stop the agent'), true, 'an expired Stop restores the shortcut')
      await enter()
      assert.deepEqual(attempted, [attempted[0], attempted[0]])
      assert.equal(attempted[0]?.kind, 'steerTurn')
      assert.equal(accepted.length, 1)
      assert.equal(draft(), '')
      await updateEngine(() => held.release())
    },
    1,
    { 'general.followUpBehavior': 'steer' },
    (engine) => {
      engine.decide = (command) => (command.kind === 'interrupt' ? 'Stop was refused.' : undefined)
      held = engine.hold(({ args }) => args?.command?.kind === 'interrupt')
    }
  )
})

test('with Steer chosen in Settings, Enter steers the working Turn and Mod+Enter queues', async () => {
  await withComposer(
    'working',
    async ({ enter, editDraft, draft, accepted }) => {
      await enter()
      assert.equal(draft(), '')
      await editDraft('Then update the changelog.')
      await enter(true)
      assert.deepEqual(
        accepted.map((command) => [command.kind, 'text' in command ? command.text : undefined]),
        [
          ['steerTurn', 'Check the failing test'],
          ['queueMessage', 'Then update the changelog.']
        ]
      )
    },
    0,
    { 'general.followUpBehavior': 'steer' }
  )
})

test('with Steer preferred, Enter can steer after a Mod+Enter Queue receipt is lost', async () => {
  await withComposer(
    'working',
    async ({ enter, visible, draft, attempted, accepted }) => {
      await enter(true)
      assert.match(visible(), /may not have been sent/)
      assert.equal(draft(), 'Check the failing test')

      await enter()
      assert.deepEqual(
        attempted.map((command) => command.kind),
        ['queueMessage', 'steerTurn']
      )
      assert.notEqual(attempted[1]?.commandId, attempted[0]?.commandId)
      assert.equal(accepted.length, 2)
      assert.equal(draft(), '')
    },
    1,
    { 'general.followUpBehavior': 'steer' }
  )
})

for (const outcome of ['accepted', 'refused']) {
  test(`a lost ${outcome} alternate Queue receipt can be retried while the model catalog is checking`, async () => {
    let engine: Engine
    await withComposer(
      'working',
      async ({ enter, updateEngine, editDraft, visible, draft, attempted, accepted }) => {
        await enter(true)
        assert.equal(attempted[0]?.kind, 'queueMessage')
        assert.match(visible(), /may not have been sent/)

        const check = engine.snapshot.providerChecks[0]!
        await updateEngine(() =>
          engine.emit({
            kind: 'providerCheckChanged',
            check: { ...check, checking: true }
          })
        )
        await enter(true)
        assert.equal(draft(), 'Check the failing test', 'a second lost receipt keeps the draft')
        await enter(true)
        assert.deepEqual(attempted, [attempted[0], attempted[0], attempted[0]])
        if (outcome === 'accepted') {
          assert.equal(accepted.length, 1)
          assert.equal(draft(), '')
          await editDraft('Queue another follow-up')
        } else {
          assert.equal(accepted.length, 0)
          assert.match(visible(), /The original queue request was refused/)
          assert.equal(draft(), 'Check the failing test')
        }

        await enter(true)
        assert.equal(attempted.length, 3, 'a fresh Queue waits for the model catalog')
        assert.match(visible(), /Provider model catalog is unavailable/)
        await updateEngine(() => engine.emit({ kind: 'providerCheckChanged', check }))
        await enter(true)
        assert.equal(attempted[3]?.kind, 'queueMessage')
        assert.notEqual(attempted[3]?.commandId, attempted[0]?.commandId)
        assert.equal(draft(), '')
      },
      2,
      { 'general.followUpBehavior': 'steer' },
      (scripted) => {
        engine = scripted
        let refuse = outcome === 'refused'
        scripted.decide = (command) => {
          if (command.kind !== 'queueMessage' || !refuse) return
          refuse = false
          return 'The original queue request was refused.'
        }
      }
    )
  })
}

// Every shipped provider steers since D-83; the capability, not the provider's name, still decides,
// so this check declares none on a stand-in.
test('with Steer chosen, Enter queues when the provider declares no steering and the queued row says why', async () => {
  await withComposer(
    'working',
    async ({ enter, visible, draft, accepted, hasButton }) => {
      await enter()
      assert.equal(draft(), '')
      assert.deepEqual(
        accepted.map((command) => command.kind),
        ['queueMessage']
      )
      assert.match(visible(), /Sends after this turn\. Claude Code can't steer a turn in progress\./)
      assert.equal(hasButton('Steer'), false, 'a provider that never steers offers no Steer')
    },
    0,
    { 'general.followUpBehavior': 'steer' },
    (engine) => {
      const [check] = engine.snapshot.providerChecks
      engine.snapshot = {
        ...engine.snapshot,
        providerChecks: [{ ...check!, provider: 'Claude', capabilities: { ...check!.capabilities, steering: false } }]
      }
      const addSession = engine.addSession.bind(engine)
      engine.addSession = (id, options) =>
        addSession(id, {
          ...options,
          summary: {
            ...options.summary,
            provider: 'Claude',
            latestModelSelection: { provider: 'Claude', model: 'model-a', effort: 'high' },
            steerableTurnId: undefined
          }
        })
    }
  )
})

test('with Steer chosen, a queued row of a Turn not ready to steer keeps a disabled Steer that says why', async () => {
  await withComposer(
    'working',
    async ({ enter, visible, accepted }) => {
      await enter()
      assert.deepEqual(
        accepted.map((command) => command.kind),
        ['queueMessage']
      )
      assert.match(visible(), /Sends after this turn\. This turn isn't ready to steer yet\./)
      const steer = [...document.querySelectorAll<HTMLButtonElement>('button')].find(
        (button) => button.textContent === 'Steer'
      )
      assert.equal(steer?.disabled, true)
      assert.equal(steer?.parentElement?.getAttribute('aria-label'), "Steer: This turn isn't ready to steer yet.")
    },
    0,
    { 'general.followUpBehavior': 'steer' },
    (engine) => {
      const addSession = engine.addSession.bind(engine)
      engine.addSession = (id, options) =>
        addSession(id, { ...options, summary: { ...options.summary, steerableTurnId: undefined } })
    }
  )
})

/**
 * GEN-293: a queued message is edited in the composer as in T3 Code. The engine of these tests
 * applies an edit to its queue, or refuses it as the engine does once the message left the queue.
 */
function editingEngine(options: { refuse?: boolean } = {}) {
  return (engine: Engine) => {
    const invoke = engine.invoke.bind(engine)
    engine.invoke = async (name, args) => {
      const command = args?.command
      if (command?.kind !== 'editQueuedMessage') return invoke(name, args)
      ;(engine as unknown as { dispatched: Command[] }).dispatched.push(command)
      const session = engine.snapshot.sessions.find((row) => row.id === command.sessionId)!
      const queued = session.queue.entries.some((entry) => entry.id === command.messageId)
      const receipt = {
        commandId: command.commandId,
        sessionId: command.sessionId,
        projectId: null,
        turnId: null,
        accepted: queued && !options.refuse,
        error: queued && !options.refuse ? null : 'Queued message is no longer queued'
      }
      if (receipt.accepted) {
        const changed = {
          ...session,
          queue: {
            ...session.queue,
            entries: session.queue.entries.map((entry) =>
              entry.id === command.messageId ? { ...entry, text: command.text } : entry
            )
          }
        }
        engine.snapshot = { ...engine.snapshot, sessions: [changed] }
        engine.emit({ kind: 'sessionChanged', session: changed })
      }
      return receipt
    }
  }
}
const editCommands = (engine: { dispatched: Command[] }) =>
  engine.dispatched.filter((command) => command.kind === 'editQueuedMessage')

test('Edit loads a queued message into the composer, Enter saves it and the draft comes back', async () => {
  let engine: Engine | undefined
  await withComposer(
    'working',
    async ({ enter, click, type, editDraft, visible, draft }) => {
      await enter()
      await editDraft('Unrelated draft')
      await click('Edit in the composer')
      assert.equal(draft(), 'Check the failing test')
      assert.match(visible(), /Editing a queued message/)
      assert.match(visible(), /Editing in the composer/)
      assert.equal(document.activeElement?.getAttribute('aria-label'), 'Message', 'the box takes focus')
      await type('Check the failing test twice')
      await enter()
      const [edit] = editCommands(engine as unknown as { dispatched: Command[] })
      assert.equal(edit?.kind === 'editQueuedMessage' && edit.text, 'Check the failing test twice')
      assert.deepEqual(edit?.kind === 'editQueuedMessage' && edit.attachmentIds, [])
      assert.equal(draft(), 'Unrelated draft', "the Session's draft waited untouched")
      assert.doesNotMatch(visible(), /Editing a queued message/)
      assert.match(visible(), /Check the failing test twice/)
    },
    0,
    {},
    (scripted) => {
      engine = scripted
      editingEngine()(scripted)
    }
  )
})

test('Save beside Cancel saves an edit while the send slot holds Stop', async () => {
  let engine: Engine | undefined
  await withComposer(
    'working',
    async ({ enter, click, type, visible }) => {
      await enter()
      await click('Edit in the composer')
      await type('Check both failing tests')
      await click('Save the queued message')
      const dispatched = (engine as unknown as { dispatched: Command[] }).dispatched
      const [edit] = editCommands({ dispatched })
      assert.equal(edit?.kind === 'editQueuedMessage' && edit.text, 'Check both failing tests')
      assert.equal(
        dispatched.some((command) => command.kind === 'interrupt'),
        false
      )
      assert.doesNotMatch(visible(), /Editing a queued message/)
    },
    0,
    {},
    (scripted) => {
      engine = scripted
      editingEngine()(scripted)
    }
  )
})

test('Escape cancels an edit without stopping the Turn or changing the queued message', async () => {
  let engine: Engine | undefined
  await withComposer(
    'working',
    async ({ enter, click, type, key, visible, draft }) => {
      await enter()
      await click('Edit in the composer')
      await type('Something else')
      await key('Escape')
      assert.equal(draft(), '')
      assert.doesNotMatch(visible(), /Editing a queued message/)
      assert.match(visible(), /Check the failing test/)
      const dispatched = (engine as unknown as { dispatched: Command[] }).dispatched
      assert.equal(editCommands({ dispatched }).length, 0)
      assert.equal(
        dispatched.some((command) => command.kind === 'interrupt'),
        false,
        'Escape left the Turn working'
      )
    },
    0,
    {},
    (scripted) => {
      engine = scripted
      editingEngine()(scripted)
    }
  )
})

test('cancelling an edit from either Cancel returns focus to the message box', async () => {
  await withComposer(
    'working',
    async ({ enter, click, activate, visible }) => {
      await enter()
      const cancel = (where: string) =>
        [...document.querySelectorAll<HTMLButtonElement>(`${where} button`)].find(
          (button) => button.getAttribute('aria-label') === 'Cancel editing the queued message'
        )!
      for (const where of ['[data-slot="queued-messages"]', '[data-slot="composer-editing"]']) {
        await click('Edit in the composer')
        await activate(cancel(where))
        assert.doesNotMatch(visible(), /Editing a queued message/)
        assert.equal(document.activeElement?.getAttribute('aria-label'), 'Message', `${where} gave focus back`)
      }
    },
    0,
    {},
    editingEngine()
  )
})

test('a refused queue edit joins the draft and preserves its removable Session link', async () => {
  await withComposer(
    'working',
    async ({ enter, click, type, editDraft, visible, draft }) => {
      await enter()
      await editDraft('Kept draft\n\n[[read_session session_id="open"]]')
      await click('Edit in the composer')
      await type('Edited before it started')
      await enter()
      assert.doesNotMatch(visible(), /Editing a queued message/)
      assert.equal(draft(), 'Kept draft\n\nEdited before it started')
      assert.ok(document.querySelector('[aria-label^="Remove session reference"]'))
      assert.match(visible(), /Queued message is no longer queued\. The edited text is in the draft\./)
    },
    0,
    {},
    editingEngine({ refuse: true })
  )
})

for (const followUp of ['queue', 'steer']) {
  test(`with ${followUp} chosen, only the Steer key works while the provider model catalog is being checked`, async () => {
    await withComposer(
      'working',
      async ({ enter, draft, visible, attempted }) => {
        const queueKeyIsModified = followUp === 'steer'
        await enter(queueKeyIsModified)
        assert.equal(draft(), 'Check the failing test')
        assert.match(visible(), /Provider model catalog is unavailable/)
        assert.equal(attempted.length, 0, 'the Queue key does not send while the catalog is unavailable')

        await enter(!queueKeyIsModified)
        assert.equal(draft(), '')
        assert.deepEqual(
          attempted.map((command) => command.kind),
          ['steerTurn']
        )
      },
      0,
      { 'general.followUpBehavior': followUp },
      (engine) => {
        engine.snapshot = {
          ...engine.snapshot,
          providerChecks: engine.snapshot.providerChecks.map((check) => ({ ...check, checking: true }))
        }
      }
    )
  })
}

test('a queued delegated result offers Delete while a regular message also offers Edit and Steer', async () => {
  await withComposer(
    'working',
    async () => {
      const queue = document.querySelector('[data-slot="queued-messages"]')!
      const controls = (text: string) =>
        Array.from(queue.querySelectorAll('li'))
          .find((row) => row.textContent?.includes(text))
          ?.querySelectorAll('button')
      const actions = (text: string) =>
        Array.from(controls(text) ?? [], (button) => button.getAttribute('aria-label') ?? button.textContent)
      assert.deepEqual(actions('A delegated task ended'), ['Delete queued message'])
      assert.deepEqual(actions('Run the slow tests next'), ['Steer', 'Edit in the composer', 'Delete queued message'])
    },
    0,
    {},
    (engine) => {
      const addSession = engine.addSession.bind(engine)
      engine.addSession = (id, options) => {
        const session = addSession(id, options)
        const entry = { modelSelection: session.latestModelSelection, runtimeMode: 'Default', workModes: null }
        const changed = {
          ...session,
          queue: {
            ...session.queue,
            entries: [
              { ...entry, id: 'delivery', text: 'A delegated task ended', delegatedTaskIds: ['task'] },
              { ...entry, id: 'regular', text: 'Run the slow tests next' }
            ]
          }
        }
        engine.snapshot = { ...engine.snapshot, sessions: [changed] }
        return changed
      }
    }
  )
})
