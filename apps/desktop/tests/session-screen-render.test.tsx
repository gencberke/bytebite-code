import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  EngineUpdate,
  HistoryItem,
  HistoryTextValue,
  ProviderCheck,
  ReadWorkspaceFileRequest,
  SessionFindResults,
  SessionSummary,
  Snapshot,
  TurnOverview
} from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Harness = {
  ScriptedEngine: new () => {
    snapshot: Snapshot
    dispatched: Command[]
    handlers: Map<string, (args: Record<string, unknown>) => unknown>
    addSession(
      id: string,
      options?: { turns?: number; status?: TurnOverview['status']; summary?: Partial<SessionSummary> }
    ): unknown
    latestTurn(id: string): TurnOverview | undefined
    changeTurn(turn: TurnOverview): void
    emit(update: EngineUpdate): void
  }
  openRealController(engine: unknown): Promise<{ controller: SessionController; close(): void }>
  providerCheck(instanceId: string, name: string): ProviderCheck
  sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary
  historyItem(
    sessionId: string,
    turnId: string,
    id: string,
    position: number,
    patch?: Partial<HistoryItem>
  ): HistoryItem
  textValue(id: string, text: string): HistoryTextValue
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

/**
 * A change to another Session in the sidebar re-renders the sidebar, not the open Session
 * (GEN-175). Renders are read from React's commits through the DevTools hook, so the test
 * names components, not how they subscribe.
 */
type Fiber = {
  tag: number
  type: unknown
  flags: number
  child: Fiber | null
  sibling: Fiber | null
}
const PERFORMED_WORK = 1
const FUNCTION_TAGS = new Set([0, 11, 14, 15])

// React keeps the first DevTools hook it sees. Route each commit to the mounted test.
let recordCommit: ((root: Fiber) => void) | undefined
const renderHook = {
  supportsFiber: true,
  isDisabled: false,
  renderers: new Map(),
  inject: () => 1,
  checkDCE() {},
  onScheduleFiberRoot() {},
  onCommitFiberUnmount() {},
  onPostCommitFiberRoot() {},
  onCommitFiberRoot(_id: number, root: { current: Fiber }) {
    recordCommit?.(root.current)
  }
}

async function mountScreen(setup: (engine: InstanceType<Harness['ScriptedEngine']>, harness: Harness) => void) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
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
  window.document.documentElement.dataset.motion = 'reduced'
  // A fiber rendered in a commit when it performed work and is not the object the last commit
  // already held (subtrees React skips keep their previous fibers, flags included).
  let previous = new Set<Fiber>()
  let renders: string[] = []
  recordCommit = (root) => {
    const seen = new Set<Fiber>()
    const stack: Fiber[] = root.child ? [root.child] : []
    while (stack.length) {
      const fiber = stack.pop()!
      if (fiber.sibling) stack.push(fiber.sibling)
      if (fiber.child) stack.push(fiber.child)
      if (!FUNCTION_TAGS.has(fiber.tag)) continue
      seen.add(fiber)
      if (previous.has(fiber) || !(fiber.flags & PERFORMED_WORK)) continue
      const type = fiber.type as { name?: string; displayName?: string; type?: { name?: string } } | undefined
      renders.push(type?.displayName ?? type?.name ?? type?.type?.name ?? '?')
    }
    previous = seen
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['CustomEvent', window.CustomEvent],
    ['NodeFilter', window.NodeFilter],
    ['CSS', { escape: (id: string) => id }],
    ['MouseEvent', window.MouseEvent],
    ['FocusEvent', window.FocusEvent],
    ['Element', window.Element],
    ['Node', window.Node],
    ['KeyboardEvent', window.KeyboardEvent],
    ['Event', window.Event],
    ['DOMRect', window.DOMRect],
    ['SVGElement', window.SVGElement],
    [
      'CSSStyleSheet',
      class {
        replaceSync() {}
      }
    ],
    ['IntersectionObserver', ResizeObserverStub],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true],
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', renderHook]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const harness = (await import(harnessUrl)) as Harness
  const engine = new harness.ScriptedEngine()
  setup(engine, harness)
  const app = await harness.openRealController(engine)
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  await React.act(async () => {
    root.render(
      <TooltipProvider>
        <SessionScreen controller={app.controller} />
      </TooltipProvider>
    )
  })
  return {
    React,
    window,
    container,
    engine,
    harness,
    app,
    flush,
    renders: () => renders,
    clearRenders: () => {
      renders = []
    },
    async close() {
      await React.act(async () => root.unmount())
      app.close()
      recordCommit = undefined
      for (const [name, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test('a locked Session names its account without offering a switch', async () => {
  const screen = await mountScreen((engine, harness) => {
    engine.snapshot.providerChecks.push(harness.providerCheck('work', 'Codex'))
    engine.snapshot.providerProfiles.push({
      id: 'p1',
      revision: 'r1',
      providerInstance: 'work',
      driver: 'codex',
      displayName: 'Work',
      configHome: '/work',
      executablePath: null
    })
    engine.addSession('locked', { summary: { providerInstance: 'work' } })
  })
  const { React, app, container, flush } = screen
  try {
    await React.act(async () => {
      await app.controller.select('locked')
    })
    await flush()
    const trigger = container.querySelector<HTMLButtonElement>('[data-model-picker]')!
    assert.equal(trigger.getAttribute('aria-label'), 'Model and options, Codex · Work')
    await React.act(async () => trigger.click())
    assert.ok(document.querySelector('[role="img"][aria-label="Codex · Work"]'))
    assert.equal(document.querySelector('[role="group"][aria-label="Harness"]'), null)
  } finally {
    await screen.close()
  }
})

test('the first OpenCode Session can change its newly learned effort without choosing a different model', async () => {
  const screen = await mountScreen((engine, harness) => {
    const check = harness.providerCheck('opencode', 'OpenCode')
    check.catalogRevision = 'r1'
    check.availability!.models[0]!.efforts = []
    check.availability!.models[0]!.defaultEffort = ''
    engine.snapshot.providerChecks.push(check)
    engine.addSession('first', {
      summary: {
        provider: 'OpenCode',
        providerInstance: 'opencode',
        latestModelSelection: { provider: 'OpenCode', model: 'model-a', effort: null }
      }
    })
  })
  const { React, app, container, engine, flush, window } = screen
  try {
    await React.act(async () => {
      await app.controller.select('first')
    })
    await flush()
    const trigger = container.querySelector<HTMLButtonElement>('[data-model-picker]')!
    assert.doesNotMatch(trigger.textContent!, /Default/)
    const check = engine.snapshot.providerChecks.find((item) => item.providerInstance === 'opencode')!
    const model = { ...check.availability!.models[0]!, efforts: ['low', 'high', 'default'], defaultEffort: 'default' }
    await React.act(async () =>
      engine.emit({
        kind: 'providerCheckChanged',
        check: {
          ...check,
          availability: { ...check.availability!, models: [model] }
        }
      })
    )
    await flush()
    await React.act(async () => trigger.click())
    const effort = document.querySelector('[role="slider"][aria-label="Effort"]')
    assert.equal(effort?.getAttribute('aria-valuetext'), 'Default')
    assert.equal(
      engine.dispatched.some((command) => command.kind === 'configureSessionModel'),
      false
    )
    await React.act(async () => {
      effort!.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }))
    })
    await flush()
    const command = engine.dispatched.find((entry) => entry.kind === 'configureSessionModel')
    assert.equal(command?.modelSelection.effort, 'high')
    assert.equal(command?.expectedProviderInstance, 'opencode')
  } finally {
    await screen.close()
  }
})

test("another Session's title change renders its sidebar row, not the open Session", async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('open', { turns: 2, summary: { title: 'Open Session' } })
    engine.addSession('other', { turns: 1, summary: { title: 'Other Session' } })
  })
  const { React, container, engine, harness, app, flush, renders, clearRenders } = screen
  try {
    await React.act(async () => {
      await app.controller.select('open')
    })
    await flush()
    assert.equal(app.controller.read().selected, 'open')
    assert.ok(container.querySelector('[data-turn-id="open-t2"]'), 'the open Session shows its latest Turn')
    assert.ok(container.querySelector('textarea[aria-label="Message"]'), 'the composer is mounted')
    assert.match(container.textContent ?? '', /Other Session/)

    clearRenders()
    await React.act(async () => {
      engine.emit({
        kind: 'sessionChanged',
        session: harness.sessionSummary('other', { title: 'Renamed elsewhere', unread: true })
      })
    })
    await flush()
    assert.match(container.textContent ?? '', /Renamed elsewhere/, 'the sidebar shows the new title')
    assert.ok(renders().includes('SessionRow'), `the sidebar row renders: ${renders().join(', ')}`)
    const openSession = renders().filter((name) =>
      ['SessionScreen', 'SessionView', 'HistoryTurn', 'HistoryContent', 'WorkControlDock', 'Composer'].includes(name)
    )
    assert.deepEqual(openSession, [], "the open Session's timeline, dock and composer do not render")

    clearRenders()
    await React.act(async () => {
      engine.emit({ kind: 'usageLimitsRemoved', providerInstance: 'other' })
    })
    await flush()
    assert.ok(renders().includes('SessionScreen'), 'the frame receives the usage update')
    assert.equal(renders().includes('HistoryTurn'), false, 'account usage leaves mounted turns alone')

    // Typing renders the composer, not the timeline or the sidebar.
    clearRenders()
    await React.act(async () => {
      app.controller.setDraft('A new message')
    })
    await flush()
    assert.equal(container.querySelector('textarea')?.value, 'A new message')
    assert.ok(renders().includes('Composer'), 'the composer renders the draft')
    const others = renders().filter((name) =>
      ['SessionScreen', 'SessionView', 'HistoryTurn', 'WorkControlDock', 'SessionRow'].includes(name)
    )
    assert.deepEqual(others, [], 'typing renders neither the timeline, the dock nor the sidebar')

    // The send block follows the snapshot without the whole screen rendering.
    await React.act(async () => {
      engine.emit({
        kind: 'sessionChanged',
        session: harness.sessionSummary('open', {
          title: 'Open Session',
          continuationUnavailableReason: 'This Session can no longer continue.'
        })
      })
    })
    await flush()
    const message = container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
    assert.equal(message.readOnly, true, 'the composer is read-only under the block the snapshot introduced')
    assert.equal(message.placeholder, 'This Session can no longer continue.')
  } finally {
    await screen.close()
  }
})

test('the first turn keeps the composer open until it ends without a confirmed provider conversation', async () => {
  const unconfirmed: Partial<SessionSummary> = {
    title: 'New Session',
    latestTurnStatus: 'working',
    providerConversationReference: null,
    continuationUnavailableReason: 'The conversation was not confirmed.'
  }
  const screen = await mountScreen((engine) => {
    engine.addSession('new', { turns: 1, status: 'working', summary: unconfirmed })
  })
  const { React, container, engine, harness, app, flush } = screen
  try {
    await React.act(async () => {
      await app.controller.select('new')
    })
    await flush()
    const message = () => container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
    assert.equal(message().readOnly, false, 'the composer takes a message while the provider confirms')
    assert.doesNotMatch(message().placeholder, /not confirmed/)

    await React.act(async () => {
      engine.changeTurn({ ...engine.latestTurn('new')!, status: 'failed', settledAtMs: 2 })
      engine.emit({
        kind: 'sessionChanged',
        session: harness.sessionSummary('new', { ...unconfirmed, latestTurnStatus: 'failed' })
      })
    })
    await flush()
    assert.equal(message().readOnly, true, 'a first turn that ended unconfirmed cannot be continued')
    assert.equal(message().placeholder, 'The conversation was not confirmed.')
  } finally {
    await screen.close()
  }
})

test('side panel toggles, workspace change refreshes and focus without failed images do not re-render the open Session', async () => {
  let changeReads = 0
  const screen = await mountScreen((engine, { historyItem, textValue }) => {
    engine.addSession('open', { turns: 1, summary: { title: 'Open Session', workspace: '/work' } })
    const turn = engine.latestTurn('open')!
    engine.changeTurn({
      ...turn,
      finalAssistantMessage: historyItem('open', turn.id, 'reply', 1, {
        text: textValue('reply:text', 'See [details](details.md#L1) for notes.')
      })
    })
    engine.handlers.set('read_workspace_changes', ({ sessionId }) => {
      changeReads++
      return {
        epoch: engine.snapshot.epoch,
        sessionId,
        workspace: '/work',
        data: {
          kind: 'ready',
          truncated: false,
          files: [
            {
              path: 'details.md',
              layer: 'unstaged',
              change: 'modified',
              availability: 'ready',
              patch: null,
              message: null,
              additions: changeReads,
              deletions: 0
            }
          ]
        }
      }
    })
    engine.handlers.set('read_workspace_file', ({ request }) => {
      const { sessionId, path } = request as ReadWorkspaceFileRequest
      return {
        sessionId,
        path,
        workspaceBinding: 'binding',
        revision: 'r1',
        sizeBytes: 12,
        content: {
          kind: 'textComplete',
          text: '# Details\n\nHi',
          startByte: 0,
          endByte: 13,
          startLine: 1,
          endLine: 3,
          totalLines: 3,
          eof: true,
          clampedLine: null,
          nextCursor: null
        }
      }
    })
  })
  const { React, window, container, app, flush, renders, clearRenders } = screen
  const timelineComponents = [
    'OpenSession',
    'SessionView',
    'OpenSessionTimeline',
    'HistoryTurn',
    'OpenSessionDock',
    'ComposerPane',
    'FileLink'
  ]
  try {
    await React.act(async () => {
      await app.controller.select('open')
    })
    await flush()
    const fileLink = container.querySelector<HTMLButtonElement>('button[title*="details.md"]')
    assert.ok(fileLink, 'file link renders in the timeline')

    // Opening the side panel mounts SidePanelPane without re-rendering OpenSession or FileLink.
    clearRenders()
    const toggle = container.querySelector<HTMLButtonElement>('button[aria-label="Show side panel"]')
    assert.ok(toggle, 'side panel toggle is available')
    await React.act(async () => {
      toggle.click()
    })
    await flush()
    assert.ok(renders().includes('SidePanelPane'), 'side panel mounts')
    assert.deepEqual(
      renders().filter((name) => timelineComponents.includes(name)),
      [],
      'opening the side panel does not re-render OpenSession, the timeline, composer or file links'
    )

    // Refreshing workspace changes updates SidePanelPane without re-rendering OpenSession.
    clearRenders()
    await React.act(async () => {
      app.controller.source.workspaceChanges?.refresh()
    })
    await flush()
    assert.ok(changeReads >= 2, 'workspace changes refreshed')
    assert.ok(renders().includes('SidePanelPane'), 'side panel renders updated workspace changes')
    assert.deepEqual(
      renders().filter((name) => timelineComponents.includes(name)),
      [],
      'refreshing workspace changes does not re-render OpenSession or the timeline'
    )

    // Window focus with no failed chat images causes neither SessionScreen nor OpenSession to re-render.
    clearRenders()
    await React.act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    await flush()
    assert.deepEqual(
      renders().filter((name) => ['SessionScreen', ...timelineComponents].includes(name)),
      [],
      'focus with no failed images does not re-render SessionScreen or OpenSession'
    )

    // Clicking the file link still opens the file in the side panel without re-rendering OpenSession.
    clearRenders()
    await React.act(async () => {
      fileLink.click()
    })
    await flush()
    assert.ok(container.querySelector('[data-slot="file-viewer"]'), 'file link opens the file in the side panel')
    assert.deepEqual(
      renders().filter((name) => timelineComponents.includes(name)),
      [],
      'opening a file tab from a conversation link does not re-render OpenSession or file links'
    )
  } finally {
    await screen.close()
  }
})

test('an agent message names its sender, follows renames and opens the sending Session', async () => {
  const screen = await mountScreen((engine, harness) => {
    engine.addSession('target')
    engine.addSession('sender', { summary: { title: 'Plan the migration' } })
    const turn = engine.latestTurn('target')!
    const user = turn.userMessage!
    engine.changeTurn({
      ...turn,
      userMessage: { ...user, text: harness.textValue(user.id, 'Review the migration'), senderSessionId: 'sender' }
    })
  })
  const { React, app, engine, container, flush, harness } = screen
  try {
    await React.act(async () => app.controller.select('target'))
    await flush()
    const from = () =>
      container.querySelector<HTMLButtonElement>('[data-slot="user-message"] [data-slot="message-sender"] button')
    assert.equal(from()?.textContent, 'Plan the migration')
    await React.act(async () => {
      engine.emit({ kind: 'sessionChanged', session: harness.sessionSummary('sender', { title: 'New plan' }) })
    })
    await flush()
    assert.equal(from()?.textContent, 'New plan')
    await React.act(async () => from()!.click())
    await flush()
    assert.equal(app.controller.read().selected, 'sender')
    assert.equal(from(), null)
  } finally {
    await screen.close()
  }
})

test('typing during a slow search skips stale scans and a rejected selection keeps the palette usable', async () => {
  const queries: string[] = []
  let release!: () => void
  const pending = new Promise<void>((resolve) => {
    release = resolve
  })
  const screen = await mountScreen((engine) => {
    engine.addSession('saved')
    engine.handlers.set('search_sessions', async ({ query }) => {
      const value = (query as { query: string }).query
      queries.push(value)
      if (value === '') await pending
      return {
        epoch: engine.snapshot.epoch,
        sequence: 0,
        query: value,
        messages: [],
        sessions: [{ sessionId: 'saved', title: 'Saved Session', titleMatches: [], recentAtMs: 1 }]
      }
    })
  })
  const { React, window, engine, flush } = screen
  try {
    await React.act(async () =>
      document.querySelector<HTMLButtonElement>('button[aria-label="Search sessions"]')!.click()
    )
    const settle = () => React.act(() => new Promise<void>((resolve) => setTimeout(resolve, 150)))
    await settle()
    const field = document.querySelector<HTMLInputElement>('[data-slot="command-input"]')!
    for (const value of ['sav', 'saved']) {
      await React.act(async () => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(field, value)
        field.dispatchEvent(new window.Event('input', { bubbles: true }))
      })
      await settle()
    }
    await React.act(async () => release())
    await flush()
    assert.deepEqual(queries, ['', 'saved'])
    engine.handlers.set('dispatch', () => ({ accepted: false, error: 'Selection was rejected' }))
    await React.act(async () => document.querySelector<HTMLElement>('[data-slot="command-item"]')!.click())
    await flush()
    assert.ok(field.isConnected)
    assert.equal(field.value, 'saved')
    assert.match(field.closest('[role="dialog"]')!.textContent!, /Retry/)
  } finally {
    release()
    await screen.close()
  }
})

test('replacing history preserves the current Find occurrence without applying Next twice', async () => {
  const screen = await mountScreen((engine, harness) => {
    engine.addSession('saved')
    const turn = engine.latestTurn('saved')!
    const user = turn.userMessage!
    const text = harness.textValue(user.id, 'match match match')
    engine.changeTurn({ ...turn, userMessage: { ...user, text } })
    engine.handlers.set('find_in_session', ({ query }) => {
      const { start, offset } = query as { start?: { occurrence: number }; offset: number }
      const occurrence = ((start?.occurrence ?? 0) + offset + 3) % 3
      return {
        epoch: engine.snapshot.epoch,
        sequence: engine.snapshot.sequence,
        sessionId: 'saved',
        query: 'match',
        totalMatches: 3,
        target: {
          turnId: turn.id,
          position: { itemId: user.id, occurrence },
          textRef: text.textRef,
          index: occurrence
        }
      } satisfies SessionFindResults
    })
  })
  const { React, app, window, flush } = screen
  try {
    await React.act(async () => app.controller.select('saved'))
    await flush()
    await React.act(async () => {
      document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true }))
    })
    const input = document.querySelector<HTMLInputElement>('[data-slot="session-find"] input')!
    const count = () => document.querySelector('[data-slot="session-find"] [role="status"]')?.textContent
    const settle = () => React.act(() => new Promise<void>((resolve) => setTimeout(resolve, 150)))
    await React.act(async () => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(input, 'match')
      input.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    await settle()
    assert.equal(count(), '1 of 3')
    await React.act(async () => document.querySelector<HTMLButtonElement>('button[aria-label="Next match"]')!.click())
    await settle()
    assert.equal(count(), '2 of 3')
    const before = app.controller.read().timeline
    await React.act(async () => app.controller.reloadHistory())
    await flush()
    assert.notEqual(app.controller.read().timeline, before)
    await settle()
    assert.equal(count(), '2 of 3')
  } finally {
    await screen.close()
  }
})

test('the palette runs an action, and the keyboard reaches waiting Sessions and tabs', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('quiet', { summary: { title: 'Quiet' } })
    engine.addSession('asks', { summary: { title: 'Asks', pendingRequests: 1 } })
    engine.handlers.set('search_sessions', ({ query }) => ({
      epoch: engine.snapshot.epoch,
      query: String(query),
      messages: [],
      sessions: []
    }))
  })
  const { React, app, window, flush } = screen
  const { isMacPlatform } = await import('../src/lib/platform-keys')
  const press = async (key: string) => {
    const event = new window.KeyboardEvent('keydown', {
      key,
      metaKey: isMacPlatform,
      ctrlKey: !isMacPlatform,
      bubbles: true,
      cancelable: true
    })
    await React.act(async () => {
      document.body.dispatchEvent(event)
    })
    await flush()
    return event.defaultPrevented
  }
  const type = async (value: string) => {
    const field = document.querySelector<HTMLInputElement>('[data-slot="command-input"]')!
    await React.act(async () => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(field, value)
      field.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    await flush()
  }
  try {
    await React.act(async () => app.controller.select('quiet'))
    await flush()
    // One tab is open, so the key is left for the window itself.
    assert.equal(await press('w'), false)

    await press('j')
    assert.equal(app.controller.read().selected, 'asks')
    // It is the only Session that waits, so the key has nowhere else to go.
    await press('j')
    assert.equal(app.controller.read().selected, 'asks')

    await press('t')
    assert.equal(app.controller.read().selected, undefined)
    const greeting = [...document.querySelectorAll<HTMLElement>('[data-slot="new-session"] button')].find(
      (button) => button.textContent === '1 session needs you'
    )
    assert.ok(greeting, 'New session names the Session that waits')
    assert.equal(await press('w'), true)
    assert.equal(app.controller.read().selected, 'asks')

    await press('k')
    await type('> short')
    const items = [...document.querySelectorAll<HTMLElement>('[data-slot="command-item"]')]
    assert.deepEqual(
      items.map((item) => item.textContent),
      [`Keyboard shortcuts${isMacPlatform ? '⌘/' : 'Ctrl+/'}`]
    )
    await React.act(async () => items[0]!.click())
    await flush()
    assert.equal(document.querySelector('[data-slot="command-input"]'), null)
    assert.match(document.querySelector('[role="dialog"]')!.textContent!, /Next session that needs you/)
  } finally {
    await screen.close()
  }
})
