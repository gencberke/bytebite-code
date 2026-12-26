import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { Command, EngineUpdate, Project, SessionSummary, Snapshot } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  snapshot: Snapshot
  archived: Map<string, SessionSummary>
  dispatched: Command[]
  decide: (command: Command) => string | undefined
  handlers: Map<string, (args: Record<string, unknown>) => unknown>
  addSession(id: string, options?: { status?: string; summary?: Partial<SessionSummary> }): SessionSummary
  emit(update: EngineUpdate): void
  fail(match: string, error: unknown): () => void
  hold(match: (call: { name: string; args: { command?: Command } }) => boolean): { release(): void }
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

const workingRefusal = 'This session has a working turn. Stop it or wait for it to finish, then archive.'
const inactivityKey = 'general.archiveAfterInactiveDays'

/** The real Session screen over a scripted engine, with a few interaction helpers. */
async function mountScreen(setup: (engine: Engine) => void) {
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
    ['AbortController', window.AbortController],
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
      <TooltipProvider>
        <SessionScreen controller={app.controller} />
      </TooltipProvider>
    )
  )
  const buttons = (label: string) =>
    [...document.querySelectorAll<HTMLButtonElement>('button')].filter(
      (button) => button.getAttribute('aria-label') === label || button.textContent?.trim() === label
    )
  const button = (label: string) => {
    const found = buttons(label)[0]
    assert.ok(found, `button ${label}`)
    return found
  }
  const keydown = (target: EventTarget, key: string) =>
    act(() => target.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, cancelable: true, key })))
  const rowIds = () =>
    [...document.querySelectorAll<HTMLElement>('[data-session-row-id]')].map((row) => row.dataset.sessionRowId)
  const menuItem = (label: string) =>
    [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((item) => item.textContent === label)
  /** Right-clicks a Session's row and opens its menu. */
  const openMenu = async (id: string) => {
    const row = document.querySelector(`[data-session-row-id="${id}"]`)!
    await act(() => row.dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true })))
  }
  /** Opens a row's or card's own "···" menu as a pointer press does. */
  const openMenuButton = async (id: string) => {
    const trigger = document.querySelector<HTMLButtonElement>(
      `[data-session-row-id="${id}"] button[aria-label^="Session actions: "]`
    )
    assert.ok(trigger, `the "···" button of ${id}`)
    await act(() =>
      trigger.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
    )
  }
  const tabIds = () =>
    [...document.querySelectorAll<HTMLElement>('[data-slot="session-tab"]')].map((tab) => tab.dataset.tabId)
  const choose = async (label: string) => {
    const item = menuItem(label)
    assert.ok(item, `menu item ${label}`)
    await act(() => item.focus())
    await keydown(item, 'Enter')
  }
  const openSettings = async () => {
    await act(() => button('Settings').click())
    const archive = [...document.querySelectorAll<HTMLButtonElement>('nav[aria-label="Pages"] button')].find(
      (b) => b.textContent === 'Archive'
    )
    assert.ok(archive)
    await act(() => archive.click())
  }
  return {
    app,
    engine,
    document,
    window,
    act,
    flush,
    button,
    buttons,
    keydown,
    rowIds,
    menuItem,
    openMenu,
    openMenuButton,
    tabIds,
    choose,
    openSettings,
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

const project: Project = { id: 'p1', name: 'ledger-api', root: '/work/ledger', pinned: false, position: 0 }

function archivedSummary(engine: Engine, id: string, archivedAtMs: number, patch: Partial<SessionSummary> = {}) {
  const row = engine.addSession(id, { summary: { title: `Archived ${id}`, ...patch } })
  engine.snapshot = { ...engine.snapshot, sessions: engine.snapshot.sessions.filter((session) => session !== row) }
  engine.archived.set(id, { ...row, archive: { archivedAtMs, reason: 'manual' } })
}

test('archiving from the Session menu leaves both sidebar views, navigates away and shows a refusal where the user is', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('pinned', { summary: { title: 'Pinned work', pinned: true } })
    engine.addSession('busy', { status: 'working', summary: { title: 'Busy work', latestTurnStatus: 'working' } })
    engine.addSession('other', { summary: { title: 'Other work' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.decide = (command) =>
      command.kind === 'archiveSession' && command.sessionId === 'busy' ? workingRefusal : undefined
  })
  const { app, engine } = screen
  try {
    await screen.act(() => void app.controller.select('pinned'))
    assert.equal(app.controller.frame.read().selected, 'pinned')
    assert.deepEqual(new Set(screen.rowIds()), new Set(['pinned', 'busy', 'other']))
    const archives = () => engine.dispatched.filter((command) => command.kind === 'archiveSession')

    // Dismissing the menu changes nothing.
    await screen.openMenu('other')
    assert.ok(screen.menuItem('Archive'), 'the menu offers Archive')
    await screen.keydown(screen.menuItem('Archive')!, 'Escape')
    assert.equal(archives().length, 0)
    assert.ok(screen.rowIds().includes('other'))

    // A refusal keeps the Session listed, interrupts nothing and says why in the open Session.
    await screen.openMenu('busy')
    await screen.choose('Archive')
    assert.equal(archives().length, 1)
    assert.ok(screen.rowIds().includes('busy'))
    assert.ok(!engine.dispatched.some((command) => command.kind === 'interrupt'))
    const refusal = `Could not archive “Busy work”. ${workingRefusal}`
    assert.equal(app.controller.selectedSession.read().error, refusal)
    assert.ok(screen.document.body.textContent?.includes(refusal))

    // The selected, pinned Session can be archived: it leaves the sidebar and the window opens New session.
    await screen.openMenu('pinned')
    await screen.choose('Archive')
    assert.deepEqual(new Set(screen.rowIds()), new Set(['busy', 'other']))
    assert.equal(app.controller.frame.read().selected, undefined, 'the New session draft shows')
    assert.equal(app.controller.selectedSession.read().error, undefined)

    // Activity view leaves it out as well, and an Activity card's own "···" button offers Archive.
    await screen.act(() => void app.controller.source.sidebarPreferences!.choose({ view: 'activity' }))
    assert.deepEqual(new Set(screen.rowIds()), new Set(['busy', 'other']))
    assert.match(
      screen.document.querySelector('[data-session-row-id="other"]')?.textContent ?? '',
      /Without a project/,
      'Activity shows the Session as a card'
    )
    await screen.openMenuButton('other')
    assert.ok(screen.menuItem('Archive'), 'the card menu offers Archive')
    await screen.keydown(screen.menuItem('Archive')!, 'Escape')
    assert.equal(archives().length, 2)

    // From the row's own "···" button too, on an unselected Session.
    await screen.act(() => void app.controller.source.sidebarPreferences!.choose({ view: 'projects' }))
    await screen.openMenuButton('other')
    await screen.choose('Archive')
    assert.deepEqual(screen.rowIds(), ['busy'])
  } finally {
    await screen.close()
  }
})

test('right-click copies the targeted Session or provider ID without opening active or archived work', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('current', { summary: { providerConversationReference: null } })
    engine.addSession('other', { summary: { providerConversationReference: 'thread-2' } })
    archivedSummary(engine, 'old', 1_000, { providerConversationReference: 'thread-3' })
  })
  const copied: string[] = []
  Object.defineProperty(screen.window.navigator, 'clipboard', {
    value: { writeText: async (value: string) => copied.push(value) }
  })
  const { controller } = screen.app
  try {
    await screen.act(() => void controller.select('current'))
    await screen.openMenu('current')
    assert.equal(screen.menuItem('Copy thread ID'), undefined)
    await screen.choose('Copy session ID')
    await screen.openMenu('other')
    await screen.choose('Copy session ID')
    await screen.act(() => void controller.source.sidebarPreferences!.choose({ view: 'activity' }))
    await screen.openMenu('other')
    await screen.choose('Copy thread ID')
    await screen.act(() => screen.button('Archived').click())
    const card = screen.document.querySelector('[role="button"][aria-label="Archived old"]')!
    for (const label of ['Copy session ID', 'Copy thread ID']) {
      await screen.act(() =>
        card.dispatchEvent(new screen.window.MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
      )
      assert.equal(screen.menuItem('Delete…'), undefined)
      await screen.choose(label)
    }
    assert.deepEqual(copied, ['current', 'other', 'thread-2', 'old', 'thread-3'])
    assert.equal(controller.frame.read().selected, 'current')
  } finally {
    await screen.close()
  }
})

test('the Activity shortcut archives only its own card and keeps a refused Turn working', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('busy', { status: 'working', summary: { title: 'Busy work', latestTurnStatus: 'working' } })
    engine.addSession('other', { summary: { title: 'Other work' } })
    engine.decide = (command) =>
      command.kind === 'archiveSession' && command.sessionId === 'busy' ? workingRefusal : undefined
  })
  const { controller } = screen.app
  try {
    await screen.act(() => void controller.select('busy'))
    await screen.act(() => void controller.source.sidebarPreferences!.choose({ view: 'activity' }))
    await screen.act(() => screen.button('Archive Busy work').click())
    assert.ok(screen.document.body.textContent?.includes(workingRefusal))
    assert.ok(!screen.engine.dispatched.some((command) => command.kind === 'interrupt'))
    await screen.act(() => screen.button('Archive Other work').click())
    assert.deepEqual(screen.rowIds(), ['busy'])
    assert.equal(controller.frame.read().selected, 'busy')
  } finally {
    await screen.close()
  }
})

test('the sidebar archive opens a read-only session and restores it without losing keyboard focus', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('active')
    archivedSummary(engine, 'old', 1_000)
  })
  try {
    const heading = screen.button('Archived')
    assert.equal(heading.getAttribute('aria-expanded'), 'false')
    await screen.act(() => heading.click())
    const card = screen.document.querySelector<HTMLElement>('[role="button"][aria-label="Archived old"]')!
    assert.ok(card)
    await screen.keydown(card, 'Enter')
    assert.equal(screen.app.controller.frame.read().selected, 'old')
    assert.ok(screen.document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')?.readOnly)
    const restore = screen.button('Restore Archived old')
    await screen.act(() => {
      restore.focus()
      restore.click()
    })
    assert.equal(screen.document.activeElement, heading)
    assert.ok(screen.rowIds().includes('old'))
    assert.equal(screen.buttons('Restore Archived old').length, 0)
    assert.equal(screen.app.controller.frame.read().selected, 'old')
  } finally {
    await screen.close()
  }
})

test('Settings lists archived Sessions newest first in pages, restores them and follows membership changes', async () => {
  let failRestore = false
  const screen = await mountScreen((engine) => {
    engine.snapshot = { ...engine.snapshot, projects: [project] }
    engine.addSession('active', { summary: { title: 'Active work' } })
    // 55 archived Sessions: a first page of 50 and five more.
    for (let index = 0; index < 55; index++)
      archivedSummary(engine, `a${index}`, 1_000 + index, index === 54 ? { projectId: 'p1' } : {})
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.decide = (command) =>
      failRestore && command.kind === 'restoreSession' ? 'Settings storage is read-only.' : undefined
  })
  const { app, document } = screen
  const titles = () =>
    [...document.querySelectorAll<HTMLButtonElement>('[data-archived-restore]')].map((restore) =>
      restore.getAttribute('aria-label')!.replace(/^Restore /, '')
    )
  try {
    await screen.openSettings()
    assert.equal(titles().length, 50, 'the first page')
    assert.equal(titles()[0], 'Archived a54', 'newest archived first')
    assert.equal(titles()[49], 'Archived a5')
    assert.match(document.body.textContent ?? '', /ledger-api · Archived/)
    assert.match(document.body.textContent ?? '', /Without a project · Archived/)

    await screen.act(() => screen.button('Show more').click())
    assert.equal(titles().length, 55)
    assert.equal(titles()[54], 'Archived a0')
    assert.equal(screen.buttons('Show more').length, 0, 'nothing more to read')

    // Restore: the row leaves the list and the Session is back in the sidebar.
    await screen.act(() => screen.button('Restore Archived a54').click())
    assert.ok(!titles().includes('Archived a54'))
    assert.ok(screen.rowIds().includes('a54'))

    // A refused Restore keeps the row and says why on it.
    failRestore = true
    await screen.act(() => screen.button('Restore Archived a53').click())
    assert.ok(titles().includes('Archived a53'))
    assert.match(document.body.textContent ?? '', /Settings storage is read-only\./)
    assert.ok(!screen.rowIds().includes('a53'))
    failRestore = false

    // An archive elsewhere appears at the top without a reload.
    await screen.act(() => void app.controller.source.sessionArchive!.archive('active'))
    assert.equal(titles()[0], 'Active work')
    assert.ok(!screen.rowIds().includes('active'))
    // A restore elsewhere removes the row.
    await screen.act(() => void app.controller.source.sessionArchive!.restore('a52'))
    assert.ok(!titles().includes('Archived a52'))
  } finally {
    await screen.close()
  }

  // A failed read offers Retry; Retry reads the list.
  let stop!: () => void
  const failing = await mountScreen((engine) => {
    stop = engine.fail('read_archived_sessions', new Error('The archive could not be read.'))
    archivedSummary(engine, 'old', 1_000)
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  try {
    await failing.openSettings()
    assert.match(failing.document.body.textContent ?? '', /The archive could not be read\./)
    stop()
    await failing.act(() => failing.button('Retry').click())
    assert.ok(failing.buttons('Restore Archived old').length)
  } finally {
    await failing.close()
  }

  // No archived Sessions: the list says so.
  const empty = await mountScreen((engine) => {
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  try {
    await empty.openSettings()
    assert.match(empty.document.body.textContent ?? '', /No archived sessions\./)
  } finally {
    await empty.close()
  }
})

test('archive and deletion use independent presets, preserve legacy periods and recover from refused saves', async () => {
  const deleteKey = 'general.deleteAfterArchivedDays'
  let refuse = false
  const screen = await mountScreen((engine) => {
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.decide = (command) =>
      refuse && command.kind === 'saveSetting' ? 'Settings storage is read-only.' : undefined
  })
  const { engine, document } = screen
  const archive = 'Archive inactive sessions after'
  const remove = 'Delete archived sessions after'
  const chooseDays = async (label: string, current: string, next: string) => {
    await screen.keydown(screen.button(`${label}, ${current}`), 'Enter')
    const options = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
    assert.deepEqual(
      options.map((item) => item.textContent),
      ['Off', '3 days', '7 days', '14 days', '20 days', '30 days']
    )
    const item = options.find((item) => item.textContent === next)!
    await screen.act(() => item.click())
  }
  try {
    await screen.openSettings()
    assert.ok(screen.button(`${remove}, Off`))
    assert.match(document.body.textContent ?? '', /without confirmation/)
    await chooseDays(archive, 'Off', '3 days')
    await chooseDays(remove, 'Off', '7 days')
    assert.ok(engine.dispatched.some((c) => c.kind === 'setInactivityArchive' && c.days === 3))
    assert.ok(
      engine.dispatched.some((c) => c.kind === 'saveSetting' && c.setting.key === deleteKey && c.setting.value === 7)
    )
    assert.match(document.body.textContent ?? '', /3 days of inactivity.*7 days later/)
    refuse = true
    await chooseDays(remove, '7 days', '20 days')
    assert.ok(screen.button(`${remove}, 7 days`))
    assert.match(document.body.textContent ?? '', /Automatic deletion could not be saved/)
    refuse = false
    await chooseDays(archive, '3 days', 'Off')
    assert.ok(screen.button(`${remove}, 7 days`))
    await chooseDays(remove, '7 days', 'Off')
    assert.ok(engine.dispatched.some((c) => c.kind === 'clearSetting' && c.key === deleteKey))
    await screen.act(() => engine.emit({ kind: 'settingChanged', setting: { key: inactivityKey, value: 22 } }))
    assert.ok(screen.button(`${archive}, 22 days`))
    await screen.act(() => engine.emit({ kind: 'settingRemoved', key: inactivityKey }))
    assert.ok(screen.button(`${archive}, Off`))
  } finally {
    await screen.close()
  }
})

test('an archived Session opened from Settings reads its history and asks for a restore before sending', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('active', { summary: { title: 'Active work' } })
    archivedSummary(engine, 'old', 1_000)
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine, document } = screen
  const message = () => document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
  try {
    await screen.openSettings()
    await screen.act(() => screen.button('Open Archived old').click())
    assert.equal(app.controller.frame.read().selected, 'old')
    assert.equal(app.controller.read().historyRead?.error, undefined, 'its history reads')
    assert.ok(app.controller.read().timeline, 'its timeline is open')
    assert.ok(!screen.rowIds().includes('old'), 'it stays out of the sidebar')
    assert.ok(message().readOnly)
    assert.equal(message().placeholder, 'This session is archived. Restore it before sending.')

    // A later summary event for it, such as being marked read, leaves it open.
    await screen.act(() => engine.emit({ kind: 'sessionArchived', sessionId: 'old' }))
    assert.equal(app.controller.frame.read().selected, 'old')

    await screen.act(() => screen.button('Restore').click())
    assert.ok(engine.dispatched.some((command) => command.kind === 'restoreSession' && command.sessionId === 'old'))
    assert.equal(app.controller.frame.read().selected, 'old', 'the restored Session stays open')
    assert.ok(screen.rowIds().includes('old'), 'and is back in the sidebar')
    assert.ok(!message().readOnly, 'and takes messages again')
  } finally {
    await screen.close()
  }
})

test('an archived Session loses its tab: closing the last tab opens New session and a restore reopens no tab', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('first', { summary: { title: 'First work' } })
    engine.addSession('second', { summary: { title: 'Second work' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine } = screen
  const archive = app.controller.source.sessionArchive!
  const openInNewTab = async (id: string) => {
    await screen.act(() => screen.button('New session tab').click())
    await screen.act(() => void app.controller.select(id))
  }
  try {
    await screen.act(() => void app.controller.select('first'))
    await openInNewTab('second')
    assert.deepEqual(screen.tabIds(), ['first', 'second'])

    // Archiving the other tab's Session takes its tab away; restoring it does not bring the tab back.
    await screen.act(() => void archive.archive('first'))
    assert.deepEqual(screen.tabIds(), ['second'])
    await screen.act(() => void archive.restore('first'))
    assert.ok(screen.rowIds().includes('first'))
    assert.deepEqual(screen.tabIds(), ['second'])

    // Closing the last shown tab after an archive opens New session, not the archived Session.
    await openInNewTab('first')
    await screen.act(() => void app.controller.select('second'))
    assert.deepEqual(screen.tabIds(), ['second', 'first'])
    await screen.act(() => void archive.archive('first'))
    const dispatchedBefore = engine.dispatched.length
    await screen.act(() => screen.button('Close Second work').click())
    assert.equal(app.controller.frame.read().selected, undefined, 'the New session draft shows')
    assert.ok(
      !engine.dispatched
        .slice(dispatchedBefore)
        .some((command) => command.kind === 'selectSession' && command.sessionId === 'first'),
      'the archived Session is not selected'
    )
    assert.deepEqual(screen.tabIds(), ['#new-session'])
  } finally {
    await screen.close()
  }
})

test('an archived Session keeps its draft read-only, says why beside it and offers no attach, mode or model change', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('work', { summary: { title: 'Work in progress' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine, document } = screen
  const composer = () => document.querySelector<HTMLElement>('[data-slot="composer"]')!
  const message = () => composer().querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
  const archivedReason = 'This session is archived. Restore it before sending.'
  try {
    await screen.act(() => void app.controller.select('work'))
    assert.ok(composer().querySelector('button[aria-label="Attach file"]'), 'an active Session can attach')
    await screen.act(() => app.controller.setDraft('Keep this for later'))
    await screen.act(() => void app.controller.source.sessionArchive!.archive('work'))
    await screen.openSettings()
    await screen.act(() => screen.button('Open Work in progress').click())
    assert.equal(app.controller.frame.read().selected, 'work')

    assert.equal(message().value, 'Keep this for later', 'the draft is kept for a restore')
    assert.ok(message().readOnly)
    assert.equal(
      composer().querySelector('[data-slot="composer-reason"]')?.textContent,
      archivedReason,
      'the kept draft does not hide why it cannot be sent'
    )
    assert.equal(composer().querySelector('button[aria-label="Attach file"]'), null, 'nothing can be attached')
    const model = composer().querySelector<HTMLButtonElement>('button[aria-label^="Model and options, "]')
    assert.ok(model, 'the model shows')
    const configures = engine.dispatched.length
    await screen.act(() => model.click())
    assert.match(document.body.textContent ?? '', /This session is archived\. Restore it first\./)
    assert.equal(document.querySelectorAll('[role="option"], [role="menuitemradio"]').length, 0, 'no model to choose')
    assert.equal(engine.dispatched.length, configures)
  } finally {
    await screen.close()
  }
})

test('a refused Restore keeps focus on its own row when a newly archived row arrives above it meanwhile', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('active', { summary: { title: 'Active work' } })
    archivedSummary(engine, 'newer', 2_000)
    archivedSummary(engine, 'older', 1_000)
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.decide = (command) => (command.kind === 'restoreSession' ? 'Settings storage is read-only.' : undefined)
  })
  const { app, engine, document } = screen
  try {
    await screen.openSettings()
    const held = engine.hold((call) => call.name === 'dispatch' && call.args.command?.kind === 'restoreSession')
    await screen.act(() => {
      screen.button('Restore Archived older').click()
      // The pressed button is disabled while it restores; focus falls to the page.
      ;(document.activeElement as HTMLElement | null)?.blur()
    })
    // Another Session is archived meanwhile and its row arrives at the top.
    await screen.act(() => void app.controller.source.sessionArchive!.archive('active'))
    held.release()
    await screen.flush()
    assert.match(document.body.textContent ?? '', /Settings storage is read-only\./)
    assert.equal(document.activeElement?.getAttribute('aria-label'), 'Restore Archived older')
  } finally {
    await screen.close()
  }
})

test('archiving keeps a Session side panel openable while reading and intact after restore, while deleting prunes it', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('work', { summary: { title: 'Panel work' } })
    engine.addSession('doomed', { summary: { title: 'Doomed work' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine, document } = screen
  try {
    await screen.act(() => void app.controller.select('work'))
    await screen.act(() => screen.button('Show side panel').click())
    const panels = () => app.controller.source.sidePanels!.read()
    assert.ok(panels().work?.open, 'the active Session saves its side panel')

    // Archiving keeps the saved side panel for reading and restore.
    await screen.act(() => void app.controller.source.sessionArchive!.archive('work'))
    assert.ok(panels().work?.open, 'archiving does not prune the saved side panel')

    // Opening the archived Session to read keeps the side panel usable.
    await screen.openSettings()
    await screen.act(() => screen.button('Open Panel work').click())
    assert.equal(app.controller.frame.read().selected, 'work')
    assert.ok(document.querySelector('[data-slot="side-panel"]'), 'the archived Session shows its saved side panel')
    await screen.act(() => screen.button('Hide side panel').click())
    assert.equal(panels().work?.open, false, 'panel changes save while reading an archived Session')
    await screen.act(() => screen.button('Show side panel').click())
    assert.equal(panels().work?.open, true)

    // Restoring brings the Session back with its side panel intact.
    await screen.act(() => screen.button('Restore').click())
    assert.ok(panels().work?.open, 'the side panel survives restore')

    // Deleting a Session still prunes its saved side panel.
    await screen.act(() => void app.controller.select('doomed'))
    await screen.act(() => screen.button('Show side panel').click())
    assert.ok(panels().doomed?.open)
    await screen.act(() => {
      engine.emit({ kind: 'sessionRemoved', sessionId: 'doomed' })
    })
    assert.equal(panels().doomed, undefined, 'deleting a Session prunes its saved side panel')
  } finally {
    await screen.close()
  }
})

test('failed clipboard writes show the targeted ID without changing selection', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('current')
    engine.addSession('other', { summary: { providerConversationReference: 'thread-to-copy' } })
  })
  Object.defineProperty(screen.window.navigator, 'clipboard', {
    value: {
      writeText: async () => {
        throw new Error('Clipboard unavailable')
      }
    }
  })
  try {
    const { controller } = screen.app
    await screen.act(() => void controller.select('current'))
    await screen.openMenu('other')
    await screen.choose('Copy thread ID')
    assert.match(screen.document.body.textContent ?? '', /Could not copy the ID to the clipboard\. ID: thread-to-copy/)
    assert.equal(controller.frame.read().selected, 'current')
  } finally {
    await screen.close()
  }
})

test('Escape cancels a tab drag before other keyboard handlers can act', async () => {
  const screen = await mountScreen((engine) => engine.addSession('current'))
  const { window, document } = screen
  try {
    await screen.act(() => void screen.app.controller.select('current'))
    const tab = document.querySelector('[data-tab-handle="current"]')!
    // JSDOM has no hit testing. The drag stays over its original tab until Escape.
    document.elementFromPoint = () => tab
    const pointer = (type: string, clientX: number) =>
      tab.dispatchEvent(
        Object.assign(new window.MouseEvent(type, { bubbles: true, buttons: 1, clientX }), {
          isPrimary: true,
          pointerId: 1
        })
      )
    pointer('pointerdown', 0)
    pointer('pointermove', 20)
    assert.ok(tab.hasAttribute('data-tab-dragging'))
    let leaked = false
    window.addEventListener('keydown', () => {
      leaked = true
    })
    document.addEventListener('keydown', () => {
      leaked = true
    })
    const escape = new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    tab.dispatchEvent(escape)
    pointer('pointerup', 20)
    assert.equal(tab.hasAttribute('data-tab-dragging'), false)
    assert.equal(leaked, false)
    assert.equal(escape.defaultPrevented, true)
  } finally {
    await screen.close()
  }
})

test('Undo restores the Session just archived, opens it again if it was open, and says when it cannot', async () => {
  let refuseRestore = false
  const screen = await mountScreen((engine) => {
    engine.addSession('open', { summary: { title: 'Open work' } })
    engine.addSession('other', { summary: { title: 'Other work' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.decide = (command) =>
      command.kind === 'restoreSession' && refuseRestore ? 'Storage is read-only.' : undefined
  })
  const { app } = screen
  try {
    await screen.act(() => void app.controller.select('open'))
    await screen.openMenu('open')
    await screen.choose('Archive')
    assert.equal(app.controller.frame.read().selected, undefined)
    assert.match(screen.document.body.textContent!, /Archived “Open work”/)
    await screen.act(() => screen.button('Undo').click())
    assert.equal(app.controller.frame.read().selected, 'open')
    assert.ok(screen.rowIds().includes('open'))
    assert.equal(screen.buttons('Undo').length, 0)

    // Moving on to another Session or Dashboard before clicking Undo restores the Session without reopening it.
    for (const destination of ['other', 'dashboard']) {
      await screen.openMenu('open')
      await screen.choose('Archive')
      await screen.act(() => {
        if (destination === 'dashboard') void app.controller.openDashboard()
        else void app.controller.select(destination)
      })
      await screen.act(() => void app.controller.undoArchive())
      assert.ok(app.controller.read().snapshot?.sessions.some((row) => row.id === 'open'))
      if (destination === 'dashboard') assert.equal(app.controller.read().dashboard, true)
      else assert.equal(app.controller.read().selected, 'other')
      await screen.act(() => void app.controller.select('open'))
    }

    // Another Session's archive leaves the open one alone, and so does its Undo.
    await screen.openMenu('other')
    await screen.choose('Archive')
    refuseRestore = true
    await screen.act(() => screen.button('Undo').click())
    assert.equal(app.controller.frame.read().selected, 'open')
    assert.ok(!screen.rowIds().includes('other'))
    assert.equal(screen.document.activeElement?.getAttribute('aria-label'), 'Archived')
    assert.equal(app.controller.selectedSession.read().error, undefined)
    assert.match(app.controller.read().actionErrors[JSON.stringify(['session', 'other'])]!, /Storage is read-only/)
    assert.equal(screen.buttons('Undo').length, 0)
  } finally {
    await screen.close()
  }
})

test('Session actions accept the first key, restore focus on Escape and follow the next row on pointer press', async () => {
  const screen = await mountScreen((engine) => {
    engine.addSession('first', { summary: { title: 'First', pinned: true } })
    engine.addSession('second', { summary: { title: 'Second' } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  try {
    const trigger = (id: string) =>
      screen.document.querySelector<HTMLButtonElement>(`[data-session-row-id="${id}"] button[aria-haspopup="menu"]`)!
    const dismiss = async () => {
      await screen.keydown(screen.menuItem('Rename')!, 'Escape')
      assert.equal(screen.menuItem('Rename'), undefined)
    }
    for (const key of ['ArrowDown', 'Enter', ' ']) {
      await screen.act(() => trigger('first').focus())
      await screen.keydown(trigger('first'), key)
      assert.ok(screen.menuItem('Unpin'))
      assert.equal(screen.document.activeElement, screen.menuItem('Rename'))
      await dismiss()
      assert.equal(screen.document.activeElement, trigger('first'))
      await screen.act(() => trigger('second').focus())
    }
    await screen.openMenuButton('second')
    assert.ok(screen.menuItem('Pin'))
    await screen.act(() => trigger('first').focus())
    assert.equal(screen.menuItem('Rename'), undefined)
    assert.equal(screen.document.activeElement, trigger('first'))
    await screen.openMenuButton('first')
    assert.ok(screen.menuItem('Unpin'))
    await dismiss()
    assert.equal(screen.document.activeElement, trigger('first'))
  } finally {
    await screen.close()
  }
})

test('old output needs a size preview and consent before enabling or shortening, and Off clears it', async () => {
  const key = 'general.deleteOutputAfterDays'
  const previews: unknown[] = []
  const screen = await mountScreen((engine) => {
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [{ key, value: 20 }] }))
    engine.handlers.set('preview_output_deletion', ({ days }) => {
      previews.push(days)
      return { byteLength: days === 7 ? '0' : '120000000' }
    })
  })
  const { engine, document } = screen
  const label = 'Delete old command and tool output'
  const choose = async (current: string, next: string) => {
    await screen.keydown(screen.button(`${label}, ${current}`), 'Enter')
    const options = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
    assert.deepEqual(
      options.map((o) => o.textContent),
      ['Off', '7 days', '14 days', '30 days', '90 days']
    )
    await screen.act(() => options.find((o) => o.textContent === next)!.click())
  }
  try {
    await screen.openSettings()
    await choose('Off', '30 days')
    assert.match(document.body.textContent ?? '', /120 MB/)
    await screen.act(() => screen.button('Cancel').click())
    assert.ok(!engine.dispatched.some((c) => c.kind === 'saveSetting' && c.setting.key === key))
    await choose('Off', '30 days')
    await screen.act(() => screen.button('Delete output').click())
    await choose('30 days', '90 days')
    await choose('90 days', '7 days')
    assert.match(document.body.textContent ?? '', /No output will be deleted now/)
    await screen.act(() => screen.button('Enable deletion').click())
    await choose('7 days', 'Off')
    assert.deepEqual(previews, [30, 30, 7])
    assert.ok(engine.dispatched.some((c) => c.kind === 'clearSetting' && c.key === key))
    const stop = engine.fail('preview_output_deletion', new Error('No history'))
    await choose('Off', '14 days')
    assert.match(document.body.textContent ?? '', /Could not calculate/)
    assert.ok(screen.button(`${label}, Off`))
    stop()
  } finally {
    await screen.close()
  }
})
