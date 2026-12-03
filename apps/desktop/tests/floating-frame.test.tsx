import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { BackgroundTask, Command, SessionSummary, Snapshot } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  snapshot: Snapshot
  dispatched: Command[]
  decide: (command: Command) => string | undefined
  handlers: Map<string, (args: Record<string, unknown>) => unknown>
  addSession(id: string, options?: { status?: string; summary?: Partial<SessionSummary> }): SessionSummary
  emit(update: { kind: 'settingChanged'; setting: unknown }): void
  archived: Map<string, SessionSummary>
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{
    controller: SessionController
    source: { settingsStore: { load(): Promise<unknown> } }
    close(): void
  }>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

/** The real Session screen in the floating frame (GEN-290) over a scripted engine. */
async function mountFloatingScreen(setup: (engine: Engine) => void) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  class ObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.HTMLElement.prototype.hasPointerCapture = () => false
  window.HTMLElement.prototype.releasePointerCapture = () => {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLTextAreaElement', window.HTMLTextAreaElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['NodeFilter', window.NodeFilter],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['Event', window.Event],
    ['CustomEvent', window.CustomEvent],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['SVGElement', window.SVGElement],
    [
      'CSSStyleSheet',
      class {
        replaceSync() {}
      }
    ],
    ['IntersectionObserver', ObserverStub],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['ResizeObserver', ObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { WindowFrameContext } = await import('../src/app/window-frame')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const harness = (await import(harnessUrl)) as Harness
  const engine = new harness.ScriptedEngine()
  setup(engine)
  const app = await harness.openRealController(engine)
  await app.source.settingsStore.load()
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const document = window.document
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
    await React.act(() => new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve())))
  }
  const act = async (action: () => void) => {
    await React.act(async () => action())
    await flush()
  }
  await act(() =>
    root.render(
      <WindowFrameContext.Provider value="floating">
        <TooltipProvider>
          <SessionScreen controller={app.controller} />
        </TooltipProvider>
      </WindowFrameContext.Provider>
    )
  )
  /** A button by its accessible name, optionally inside a region. */
  const button = (label: string, within: ParentNode = document) => {
    const found = [...within.querySelectorAll<HTMLButtonElement>('button')].find(
      (candidate) => candidate.getAttribute('aria-label') === label || candidate.textContent?.trim() === label
    )
    assert.ok(found, `button ${label}`)
    return found
  }
  return {
    app,
    engine,
    document,
    act,
    button,
    async close() {
      await React.act(async () => root.unmount())
      app.close()
      for (const [name, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test('the floating frame: the sidebar card, the window bar title and tabs follow the app', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries', lastActivityAtMs: Date.now() - 60_000 } })
    engine.addSession('engine', { summary: { title: 'Engine IPC', lastActivityAtMs: Date.now() - 120_000 } })
    // The sidebar view is saved in the settings store; a save is accepted and echoed.
    engine.decide = (command) => {
      if (command.kind !== 'saveSetting' || command.setting.key !== 'general.sidebar') return
      queueMicrotask(() => engine.emit({ kind: 'settingChanged', setting: command.setting }))
    }
  })
  const { document, act, button } = screen
  const shell = () => document.querySelector<HTMLElement>('[data-slot="floating-shell"]')
  const bar = () => shell()!.querySelector('header')!
  const sidebar = () => document.querySelector<HTMLElement>('[data-slot="floating-sidebar"]')!
  const list = () => sidebar().querySelector<HTMLElement>('[data-slot="sidebar-list"]')
  const title = () => bar().querySelector('[data-slot="window-title"]')?.textContent
  // A tab's title, without its provider mark's name.
  const tabTitles = () =>
    [...bar().querySelectorAll<HTMLElement>('[data-slot="session-tab"] button[title]')].map((tab) => tab.title)
  try {
    assert.ok(shell(), 'the floating shell frames the window')
    assert.equal(document.querySelector('[data-slot="app-shell"]'), null, "today's shell is not drawn")

    // The New session draft: the bar names it, and the list header's New session is the current place.
    assert.equal(title(), 'New session')
    assert.equal(list()!.getAttribute('aria-label'), 'Sessions')
    assert.match(list()!.querySelector('header')!.textContent ?? '', /Sessions\s*2/, 'the list counts its Sessions')
    assert.equal(button('New session', list()!).dataset.current, 'true')
    assert.ok(document.querySelector('[data-session-row-id="ledger"]'), 'the list holds the Session rows')
    assert.equal(document.querySelector('[data-slot="status-bar"]'), null, 'the status bar moved to the rail')
    assert.ok(sidebar().querySelector('[data-slot="rail-status"]'), "the rail's foot holds the readouts")

    // A chosen Session names the bar.
    await act(() => document.querySelector<HTMLElement>('[data-session-row-id="ledger"] [role="button"]')!.click())
    assert.equal(screen.app.controller.read().selected, 'ledger')
    assert.match(title() ?? '', /Ledger retries$/, "the bar names the Session after its provider's mark")
    assert.equal(button('New session', list()!).dataset.current, undefined)

    // The bar's + opens New session in a tab beside it: from the second tab the strip takes the title's place.
    await act(() => button('New session tab', bar()).click())
    assert.equal(title(), undefined, 'the title gives way to the tabs')
    assert.deepEqual(tabTitles(), ['Ledger retries', 'New session'])
    assert.equal(
      [...bar().querySelectorAll('button')].filter(
        (candidate) => candidate.getAttribute('aria-label') === 'New session tab'
      ).length,
      1,
      "with tabs the strip's own + is the bar's only one"
    )

    // The rail switches the list's view.
    await act(() => button('Activity', sidebar()).click())
    assert.equal(list()!.getAttribute('aria-label'), 'Activity')
    assert.equal(button('Activity', sidebar()).getAttribute('aria-pressed'), 'true')
    await act(() => button('Projects', sidebar()).click())
    assert.equal(list()!.getAttribute('aria-label'), 'Sessions')

    // Hiding the sidebar folds the list away; the rail stays.
    await act(() => button('Hide sidebar').click())
    assert.equal(list(), null)
    assert.ok(sidebar().querySelector('[data-slot="sidebar-rail"]'), 'the rail is the whole sidebar')
    await act(() => button('Show sidebar').click())
    assert.ok(list(), 'the list comes back')
  } finally {
    await screen.close()
  }
})

test('the floating frame: the conversation reads on the art and the composer is one card', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries', workspace: '/work/ledger' } })
  })
  const { document, act } = screen
  try {
    // New session keeps its Project picker until its headline is drawn (GEN-290, step 2).
    assert.ok(document.querySelector('button[aria-label="Project"]'), 'New session offers the Project choice')
    assert.equal(document.querySelector('[data-slot="floating-composer"]'), null)

    await act(() => document.querySelector<HTMLElement>('[data-session-row-id="ledger"] [role="button"]')!.click())
    const flow = document.querySelector('[data-slot="plain-flow"]')
    assert.ok(flow?.querySelector('[data-turn-id]'), 'the Turns read in the plain flow')
    const card = document.querySelector('[data-slot="floating-composer"]')
    assert.ok(card?.querySelector('textarea[aria-label="Message"]'), 'the draft is in the composer card')
    assert.equal(card!.querySelector('[data-slot="composer-project"]'), null, 'the card does not repeat the folder')
  } finally {
    await screen.close()
  }
})

test('the floating frame: the detail cards sit beside the conversation and give way to the side panel', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries', workspace: '/work/ledger' } })
  })
  const { document, act, button } = screen
  const detail = () => document.querySelector<HTMLElement>('[data-slot="floating-detail"]')
  const panel = () => document.querySelector<HTMLElement>('[data-slot="floating-side-panel"]')
  try {
    await act(() => document.querySelector<HTMLElement>('[data-session-row-id="ledger"] [role="button"]')!.click())
    assert.ok(detail()?.querySelector('[data-slot="session-detail"]'), 'the Session details show as cards')
    assert.match(detail()!.textContent ?? '', /ledger/, 'the Workspace card names the folder')
    assert.equal(
      document.querySelector('button[aria-label^="Session details"]'),
      null,
      "the window bar's popover gives way to the column's toggle"
    )

    await act(() => button('Hide session details').click())
    assert.equal(detail(), null)
    await act(() => button('Show session details').click())
    assert.ok(detail(), 'the details come back')

    // The side panel takes the column's place; the details then open in a popover over it, and
    // the side panel stays open (owner, 2026-12-03).
    await act(() => button('Show side panel').click())
    assert.ok(panel(), 'the side panel shows')
    assert.equal(detail(), null, 'the side panel replaces the detail column')
    assert.equal(document.querySelector('button[aria-label="Show session details"]'), null)
    await act(() => button('Session details').click())
    const popover = document.querySelector<HTMLElement>('[role="dialog"][aria-label="Session details"]')
    assert.match(popover?.textContent ?? '', /ledger/, 'the details read in the popover')
    assert.ok(panel(), 'the side panel stays open under the popover')

    // Closing the side panel brings the column back; the popover goes with the panel.
    await act(() => button('Hide side panel').click())
    assert.equal(panel(), null)
    assert.ok(detail(), 'the details show again as cards')
    assert.equal(document.querySelector('[role="dialog"][aria-label="Session details"]'), null)
    await act(() => button('Show side panel').click())
    assert.equal(
      document.querySelector('[role="dialog"][aria-label="Session details"]'),
      null,
      'reopening the side panel does not reopen the popover'
    )
  } finally {
    await screen.close()
  }
})

test('the floating frame: the detail toggle counts a running background task while the details are hidden', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries', workspace: '/work/ledger' } })
    engine.snapshot.backgroundTaskSessions = ['ledger']
    const job: BackgroundTask = {
      id: 'job',
      turnId: null,
      itemId: null,
      kind: 'command',
      label: 'npm run dev',
      startedAtMs: Date.now() - 12_000,
      state: { kind: 'running' },
      outputRevision: 'running',
      outputWhileRunning: false
    }
    engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      sessionId,
      tasks: sessionId === 'ledger' ? [job] : []
    }))
  })
  const { document, act, button } = screen
  try {
    await act(() => document.querySelector<HTMLElement>('[data-session-row-id="ledger"] [role="button"]')!.click())
    await act(() => button('Hide session details, 1 background task').click())
    assert.equal(document.querySelector('[data-slot="floating-detail"]'), null)
    // Today's popover trigger carried the count; with the column hidden the toggle is where it shows.
    assert.equal(button('Show session details, 1 background task').textContent?.trim(), '1')
  } finally {
    await screen.close()
  }
})

test('the floating frame: the Archived row counts the archived Sessions and opens them in the list', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries' } })
    const old = engine.addSession('old', { summary: { title: 'Old notes' } })
    engine.snapshot.sessions = engine.snapshot.sessions.filter((session) => session.id !== 'old')
    engine.archived.set('old', { ...old, archive: { archivedAtMs: Date.now() - 60_000, reason: 'manual' } })
  })
  const { document, act, button } = screen
  const list = () => document.querySelector<HTMLElement>('[data-slot="sidebar-list"]')!
  const archivedRow = () => list().querySelector<HTMLElement>('[data-slot="sidebar-archived-row"]')
  try {
    assert.match(archivedRow()?.textContent ?? '', /Archived\s*1/, "the list's foot counts the archived Session")

    await act(() => archivedRow()!.click())
    assert.equal(list().getAttribute('aria-label'), 'Archived', 'the archived Sessions take the list column')
    await act(() => button('Open Old notes', list()).click())
    assert.equal(screen.app.controller.read().selected, 'old', 'a row opens its Session to read')

    await act(() => button('Restore Old notes', list()).click())
    assert.equal(button('Back to sessions', list()).isConnected, true)
    assert.match(list().textContent ?? '', /No archived sessions/, 'the restored Session leaves the list')
    await act(() => button('Back to sessions', list()).click())
    assert.equal(archivedRow(), null, 'with nothing archived the row leaves')
    assert.ok(document.querySelector('[data-session-row-id="old"]'), 'the restored Session is back in the list')
  } finally {
    await screen.close()
  }
})

test('the floating frame: Settings is a floating card without the window transparency', async () => {
  const screen = await mountFloatingScreen((engine) => {
    engine.addSession('ledger', { summary: { title: 'Ledger retries' } })
  })
  const { document, act, button } = screen
  try {
    await act(() => button('Settings').click())
    const page = document.querySelector<HTMLElement>('[data-slot="settings-page"]')
    assert.equal(page?.dataset.frame, 'floating', 'Settings opens as the floating card')
    await act(() => button('Appearance', page!).click())
    assert.match(page!.textContent ?? '', /Theme/)
    assert.doesNotMatch(
      page!.textContent ?? '',
      /Transparency/,
      "the backdrop covers the window material, so its transparency is not offered"
    )
    await act(() => button('Close settings').click())
    assert.equal(document.querySelector('[data-slot="settings-page"]'), null)
  } finally {
    await screen.close()
  }
})
