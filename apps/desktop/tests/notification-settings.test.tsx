import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import React, { type ReactNode } from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  EngineUpdate,
  HistoryItem,
  HistoryTextValue,
  SessionSummary,
  SettingsSnapshot,
  Snapshot,
  TurnOverview
} from '../src/generated/contracts'

// Native Session notifications (notifications spec, GEN-41): the Notifications page over the real
// settings source and a scripted host, and the real source turning Session changes into deliveries.

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type CallArgs = { command?: Command; [name: string]: unknown }
type Engine = {
  decide: (command: Command) => string | undefined
  handlers: Map<string, (args: CallArgs) => unknown>
  snapshot: Snapshot
  dispatched: Command[]
  calls: { name: string; args: CallArgs }[]
  listen?(name: string, handler: (event: { payload: unknown }) => void): () => void
  addSession(
    id: string,
    options?: { status?: TurnOverview['status']; summary?: Partial<SessionSummary> }
  ): SessionSummary
  emit(update: EngineUpdate): void
  hold(match: string): { promise: Promise<void>; release(): void }
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{
    controller: SessionController
    source: { settingsStore: { load(): Promise<unknown> } }
    close(): void
  }>
  turnOverview(
    sessionId: string,
    id: string,
    position: number,
    status?: TurnOverview['status'],
    patch?: Partial<TurnOverview>
  ): TurnOverview
  sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary
  textValue(id: string, preview?: string): HistoryTextValue
  historyItem(
    sessionId: string,
    turnId: string,
    id: string,
    position: number,
    patch?: Partial<HistoryItem>
  ): HistoryItem
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

type Page = {
  body: HTMLElement
  document: Document
  render(node: ReactNode): Promise<void>
  act(action: () => void | Promise<void>): Promise<void>
  flush(): Promise<void>
}

async function withPage(run: (page: Page) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['SVGElement', window.SVGElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['NodeFilter', window.NodeFilter],
    ['CustomEvent', window.CustomEvent],
    ['Element', window.Element],
    ['Node', window.Node],
    ['Event', window.Event],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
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
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  // JSX in this file uses the React imported above.
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(window.document.getElementById('root')!)
  const act = async (action: () => void | Promise<void>) => React.act(async () => action())
  try {
    await run({
      body: window.document.body,
      document: window.document,
      render: (node) => act(() => root.render(<TooltipProvider>{node}</TooltipProvider>)),
      act,
      flush: async () => {
        for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
        // A dialog returns focus on a timer after it closes.
        await React.act(() => new Promise((resolve) => setTimeout(resolve, 10)))
      }
    })
  } finally {
    await act(() => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
}

const key = 'notifications'

/**
 * A scripted engine and host: `permission` is what macOS answers, asking grants `granted`, saved
 * preferences persist, and host events reach the listeners the app registered.
 */
function scripted(
  engine: Engine,
  {
    permission = 'notDetermined',
    granted = 'authorized',
    saved
  }: { permission?: string; granted?: string; saved?: unknown } = {}
) {
  let current = permission
  let persisted = saved
  const listeners = new Map<string, (event: { payload: unknown }) => void>()
  engine.handlers.set('read_settings', (): SettingsSnapshot => ({
    sequence: engine.snapshot.sequence,
    settings: persisted === undefined ? [] : [{ key, value: persisted }]
  }))
  engine.handlers.set('notification_permission', () => current)
  engine.handlers.set('request_notification_permission', () => {
    if (current === 'notDetermined') current = granted
    return current
  })
  engine.handlers.set('deliver_notification', () => 'shown')
  engine.handlers.set('remove_notifications', () => null)
  engine.decide = (command) => {
    if (command.kind !== 'saveSetting' || command.setting.key !== key) return
    persisted = command.setting.value
    engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
  }
  engine.listen = (name, handler) => {
    listeners.set(name, handler)
    return () => listeners.delete(name)
  }
  return {
    persisted: () => persisted,
    calls: (name: string) => engine.calls.filter((call) => call.name === name),
    hostEvent: (name: string, payload: unknown = null) => listeners.get(name)?.({ payload })
  }
}

async function withNotificationsPage(
  options: Parameters<typeof scripted>[1],
  verify: (screen: {
    body: HTMLElement
    act: Page['act']
    flush: Page['flush']
    host: ReturnType<typeof scripted>
    engine: Engine
  }) => Promise<void>
) {
  await withPage(async ({ body, render, act, flush }) => {
    const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
    const { SettingsScreen } = await import('../src/screens/settings-screen')
    const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
    const engine = new ScriptedEngine()
    const host = scripted(engine, options)
    const app = await openRealController(engine)
    try {
      await app.source.settingsStore.load()
      const { controller } = app
      const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
        controller.source.providers?.read()
      )
      await render(
        <SettingsScreen
          controller={controller}
          page="notifications"
          onPageChange={() => undefined}
          onClose={() => undefined}
          updateRequests={updateRequests}
        />
      )
      await flush()
      await verify({ body, act, flush, host, engine })
    } finally {
      app.close()
    }
  })
}

const switchFor = (body: HTMLElement, label: string) =>
  body.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)
const checked = (body: HTMLElement, label: string) => switchFor(body, label)?.getAttribute('aria-checked')

test('turning Notifications on asks macOS once, saves only when allowed, and turning off removes shown ones', async () => {
  await withNotificationsPage({}, async ({ body, act, flush, host, engine }) => {
    assert.match(body.textContent ?? '', /Desktop notifications/)
    assert.equal(checked(body, 'Notifications'), 'false', 'off until turned on')
    assert.equal(switchFor(body, 'Work completes')?.disabled, true, 'categories wait for the master')
    const asking = engine.hold('request_notification_permission')
    await act(() => switchFor(body, 'Notifications')!.click())
    await flush()
    assert.match(body.textContent ?? '', /Asking macOS for permission…/)
    assert.equal(switchFor(body, 'Notifications')?.disabled, true, 'the switch is busy while macOS answers')
    assert.equal(switchFor(body, 'Notifications')?.getAttribute('aria-busy'), 'true')
    asking.release()
    await flush()
    assert.deepEqual(host.persisted(), { enabled: true, workCompletes: true, inputNeeded: true })
    assert.equal(checked(body, 'Notifications'), 'true')
    assert.equal(switchFor(body, 'Work completes')?.disabled, false)
    assert.doesNotMatch(body.textContent ?? '', /Asking macOS/)

    await act(() => switchFor(body, 'Work completes')!.click())
    await flush()
    assert.deepEqual(host.persisted(), { enabled: true, workCompletes: false, inputNeeded: true })

    await act(() => switchFor(body, 'Notifications')!.click())
    await flush()
    assert.deepEqual(host.persisted(), { enabled: false, workCompletes: false, inputNeeded: true })
    assert.equal(host.calls('request_notification_permission').length, 1, 'macOS is asked once')
    assert.deepEqual(
      host.calls('remove_notifications').map((call) => call.args.sessionId),
      [null],
      'turning off removes every shown notification and the badge'
    )
    assert.equal(checked(body, 'Work completes'), 'false', 'a category keeps its value while the master is off')
  })
})

test('a denied permission leaves the switch off and says how to allow notifications', async () => {
  await withNotificationsPage({ granted: 'denied' }, async ({ body, act, flush, host }) => {
    await act(() => switchFor(body, 'Notifications')!.click())
    await flush()
    assert.equal(checked(body, 'Notifications'), 'false')
    assert.equal(host.persisted(), undefined, 'nothing is saved')
    assert.match(
      body.textContent ?? '',
      /off for ByteBite Code in macOS\. Allow them in System\sSettings\s›\sNotifications/
    )
    assert.doesNotMatch(body.textContent ?? '', /could not be saved/)
  })
})

test('a permission withdrawn in macOS shows on the page when the app returns to the foreground', async () => {
  await withNotificationsPage(
    { permission: 'authorized', saved: { enabled: true, workCompletes: true, inputNeeded: true } },
    async ({ body, act, flush, host, engine }) => {
      assert.equal(checked(body, 'Notifications'), 'true')
      assert.doesNotMatch(body.textContent ?? '', /off for ByteBite Code/)
      engine.handlers.set('notification_permission', () => 'denied')
      await act(() => host.hostEvent('app-foreground'))
      await flush()
      assert.match(body.textContent ?? '', /off for ByteBite Code in macOS/)
      assert.equal(checked(body, 'Notifications'), 'true', 'the saved choice stays; nothing is delivered')
    }
  )
})

test('with the Notifications page closed, coming forward asks macOS nothing', async () => {
  await withPage(async ({ render, act, flush }) => {
    const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
    const engine = new ScriptedEngine()
    const host = scripted(engine, { permission: 'authorized' })
    const app = await openRealController(engine)
    try {
      await render(<div />)
      await flush()
      const reads = host.calls('notification_permission').length
      // Every focus brings the app forward; nothing shows the permission, so nothing reads it.
      await act(() => host.hostEvent('app-foreground'))
      await act(() => host.hostEvent('app-foreground'))
      await flush()
      assert.equal(host.calls('notification_permission').length, reads)
    } finally {
      app.close()
    }
  })
})

test('a build that cannot notify offers no switch and says so', async () => {
  await withNotificationsPage({ permission: 'unavailable' }, async ({ body }) => {
    assert.match(body.textContent ?? '', /Unavailable in this build\. The installed app shows notifications\./)
    assert.equal(switchFor(body, 'Notifications'), null)
    assert.equal(switchFor(body, 'Work completes'), null)
  })
})

test('saved on while macOS blocks notifications, the categories wait and nothing claims to ask macOS', async () => {
  await withNotificationsPage(
    { permission: 'denied', saved: { enabled: true, workCompletes: true, inputNeeded: false } },
    async ({ body, act, flush, engine }) => {
      assert.match(body.textContent ?? '', /off for ByteBite Code in macOS/)
      assert.equal(checked(body, 'Work completes'), 'true', 'a category keeps its saved value')
      assert.equal(switchFor(body, 'Work completes')?.disabled, true)
      assert.equal(switchFor(body, 'Input is needed')?.disabled, true)
      await act(() => switchFor(body, 'Notifications')!.click())
      await flush()
      assert.equal(checked(body, 'Notifications'), 'false')
      const reading = engine.hold('notification_permission')
      await act(() => switchFor(body, 'Notifications')!.click())
      await flush()
      assert.doesNotMatch(body.textContent ?? '', /Asking macOS/, 'macOS asks nothing once denied')
      reading.release()
      await flush()
      assert.equal(checked(body, 'Notifications'), 'false')
    }
  )
})

test('the real source delivers a completed Turn with the Session title, and a click opens its Session', async () => {
  await withPage(async ({ render, flush }) => {
    const { ScriptedEngine, openRealController, turnOverview, sessionSummary } = (await import(harnessUrl)) as Harness
    const { SessionScreen } = await import('../src/screens/session-screen')
    const engine = new ScriptedEngine()
    const host = scripted(engine, {
      permission: 'authorized',
      saved: { enabled: true, workCompletes: true, inputNeeded: true }
    })
    // The host keeps a click until the window takes it: this one came while the app started.
    let clicked: string | null = 's1'
    engine.handlers.set('take_notification_click', () => {
      const sessionId = clicked
      clicked = null
      return sessionId
    })
    engine.addSession('s1', { status: 'working', summary: { title: 'Refactor the parser' } })
    const app = await openRealController(engine)
    try {
      await app.source.settingsStore.load()
      engine.emit({
        kind: 'turnChanged',
        sessionId: 's1',
        turn: turnOverview('s1', 's1-t1', 1, 'completed', { settledAtMs: 500 })
      })
      engine.emit({
        kind: 'sessionChanged',
        session: sessionSummary('s1', { title: 'Refactor the parser', latestTurnStatus: 'completed' })
      })
      for (let round = 0; round < 5; round++) await setImmediate()
      assert.deepEqual(
        host.calls('deliver_notification').map((call) => call.args.notification),
        [{ sessionId: 's1', kind: 'completion', title: 'Session completed', body: 'Refactor the parser' }]
      )
      const { controller } = app
      await render(<SessionScreen controller={controller} />)
      await flush()
      assert.equal(controller.frame.read().selected, 's1', 'a click before the window listened opens its Session')
      clicked = 'gone'
      host.hostEvent('notification-clicked')
      await flush()
      assert.equal(controller.frame.read().selected, undefined, 'a Session that no longer exists opens New session')
      assert.equal(controller.actionError, 'The session from this notification no longer exists.')
    } finally {
      app.close()
    }
  })
})

test('a delegated child notifies only when it waits for the user, naming the child and opening its parent', async () => {
  await withPage(async () => {
    const { ScriptedEngine, openRealController, turnOverview, sessionSummary, textValue, historyItem } = (await import(
      harnessUrl
    )) as Harness
    const engine = new ScriptedEngine()
    const host = scripted(engine, {
      permission: 'authorized',
      saved: { enabled: true, workCompletes: true, inputNeeded: true }
    })
    const delegatedBy = { parentSessionId: 'parent', taskId: 'task-1' }
    engine.addSession('parent', { status: 'working', summary: { title: 'Plan the release' } })
    engine.addSession('child', { status: 'working', summary: { title: 'Review the diff', delegatedBy } })
    engine.addSession('failing', { status: 'working', summary: { title: 'Run the tests', delegatedBy } })
    // A task's Turn is started by its brief, the parent's agent's message.
    const brief = (id: string, turnId: string) =>
      historyItem(id, turnId, `${turnId}-user`, 0, { kind: 'userMessage', senderSessionId: 'parent' })
    const app = await openRealController(engine)
    try {
      await app.source.settingsStore.load()
      // A child's end reaches its parent as a delivery Turn: the child itself notifies nothing.
      for (const [id, status] of [
        ['child', 'completed'],
        ['failing', 'failed']
      ] as const) {
        engine.emit({
          kind: 'turnChanged',
          sessionId: id,
          turn: turnOverview(id, `${id}-t1`, 1, status, { settledAtMs: 500, userMessage: brief(id, `${id}-t1`) })
        })
        engine.emit({
          kind: 'sessionChanged',
          session: sessionSummary(id, {
            title: id === 'child' ? 'Review the diff' : 'Run the tests',
            latestTurnStatus: status,
            delegatedBy
          })
        })
      }
      engine.emit({
        kind: 'turnChanged',
        sessionId: 'child',
        turn: turnOverview('child', 'child-t2', 2, 'working', { userMessage: brief('child', 'child-t2') })
      })
      engine.emit({
        kind: 'sessionChanged',
        session: sessionSummary('child', { title: 'Review the diff', latestTurnStatus: 'working', delegatedBy })
      })
      for (let round = 0; round < 5; round++) await setImmediate()
      assert.deepEqual(host.calls('deliver_notification'), [], 'a child completing or failing notifies nothing')

      // A child waiting for an approval notifies, names the child and, as a click opens the
      // notification's Session, opens the parent.
      engine.emit({
        kind: 'requestChanged',
        sessionId: 'child',
        request: {
          question: null,
          id: 'approval-1',
          turnId: 'child-t2',
          providerReference: 'provider-1',
          itemId: null,
          title: 'Run a command',
          subject: 'pnpm test',
          isCommand: true,
          reason: '',
          scope: '',
          details: '',
          options: [],
          status: 'pending',
          selectedOption: null,
          responseSubmitted: false,
          uncertain: false
        },
        history: {
          id: 'approval-1',
          turnId: 'child-t2',
          itemId: null,
          position: 1,
          status: 'pending',
          isQuestion: false,
          hasSelectedOption: false,
          responseSubmitted: false,
          uncertain: false,
          title: textValue('approval-title', 'Run a command'),
          subject: textValue('approval-subject', 'pnpm test'),
          selectedOptionLabel: null,
          questionCount: 0,
          hasAnswers: false
        }
      })
      for (let round = 0; round < 5; round++) await setImmediate()
      assert.deepEqual(
        host.calls('deliver_notification').map((call) => call.args.notification),
        [{ sessionId: 'parent', kind: 'approval', title: 'Approval needed', body: 'Review the diff' }]
      )

      // Another Session's agent messages the child: that Turn's result reaches that agent, not the
      // parent, so its end notifies like any Session's (sixth outside review).
      const message = historyItem('child', 'child-t3', 'child-t3-user', 0, {
        kind: 'userMessage',
        senderSessionId: 'other'
      })
      engine.emit({
        kind: 'turnChanged',
        sessionId: 'child',
        turn: turnOverview('child', 'child-t3', 3, 'completed', { settledAtMs: 900, userMessage: message })
      })
      engine.emit({
        kind: 'sessionChanged',
        session: sessionSummary('child', { title: 'Review the diff', latestTurnStatus: 'completed', delegatedBy })
      })
      for (let round = 0; round < 5; round++) await setImmediate()
      assert.deepEqual(
        host
          .calls('deliver_notification')
          .map((call) => call.args.notification)
          .slice(1),
        [{ sessionId: 'child', kind: 'completion', title: 'Session completed', body: 'Review the diff' }]
      )
    } finally {
      app.close()
    }
  })
})

test('a click that starts the app waits for the first snapshot', async () => {
  await withPage(async () => {
    const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
    const engine = new ScriptedEngine()
    scripted(engine, { permission: 'authorized' })
    engine.addSession('s1', { status: 'completed' })
    const connecting = engine.hold('connect')
    const app = await openRealController(engine)
    try {
      const opening = app.controller.openFromNotification('s1')
      connecting.release()
      await opening
      assert.equal(app.controller.frame.read().selected, 's1')
      assert.equal(app.controller.actionError, undefined)
    } finally {
      app.close()
    }
  })
})
