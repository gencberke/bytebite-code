import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  CommandReceipt,
  EngineUpdate,
  SessionSummary,
  Snapshot,
  TurnOverview,
  TurnStatus
} from '../src/generated/contracts'

const engineUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type Engine = {
  snapshot: Snapshot
  controls: Map<string, { runtimePresent: boolean }>
  addSession(
    id: string,
    options: { turns: number; status: TurnStatus; summary: Partial<SessionSummary> }
  ): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  invoke(name: string, args: { command?: Command }): Promise<unknown>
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
    hasButton(label: string): boolean
    changeTurn(turnId: string): Promise<void>
    editDraft(text: string): Promise<void>
    visible(): string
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
    const setSteerableTurn = (turnId: string) => {
      session = { ...session, latestTurnStatus: 'working', steerableTurnId: turnId }
      engine.snapshot = { ...engine.snapshot, sessions: [session] }
      engine.controls.set(id, { runtimePresent: true })
      engine.emit({ kind: 'sessionChanged', session })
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
        engine.snapshot = { ...engine.snapshot, sessions: [session] }
        engine.emit({ kind: 'sessionChanged', session })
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
        hasButton: (label) => Boolean(button(label)),
        changeTurn,
        editDraft,
        visible: () => container.textContent ?? '',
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

test('a second Enter resolves Send after its committed Turn starts working', async () => {
  await withComposer('completed', async ({ enter, visible, draft, attempted, accepted }) => {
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
  })
})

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

test('with Steer chosen, Enter in a Claude Code Session queues and the queued row says why it did not steer', async () => {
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
        addSession(id, { ...options, summary: {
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
