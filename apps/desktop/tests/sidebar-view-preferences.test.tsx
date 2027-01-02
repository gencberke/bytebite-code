import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { SettingsPageId } from '../src/components/settings/settings-view'
import type { Command, CommandReceipt, EngineUpdate, SessionSummary, Snapshot } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Call = { name: string; args: { command?: Command } }
type Engine = {
  decide: (command: Command) => string | undefined
  handlers: Map<string, () => unknown>
  snapshot: Snapshot
  dispatched: Command[]
  addSession(id: string, options?: { status?: string; summary?: Partial<SessionSummary> }): SessionSummary
  emit(update: EngineUpdate): void
  hold(match: (call: Call) => boolean): { release(): void }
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

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const key = 'general.sidebar'
const datesOnly = { attention: false, lastActivity: true }
const combined = { attention: true, lastActivity: true }
const cards = { layout: 'reply', harness: 'start', computerNames: 'others' }
const isSidebarSave = (command: Command | undefined) => command?.kind === 'saveSetting' && command.setting.key === key

test('the sidebar view and Activity groups are saved, restored, and a refused save returns the saved choice', async () => {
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

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SidebarPane } = await import('../src/screens/session-list-panes')
  const { SettingsScreen } = await import('../src/screens/settings-screen')
  const { useSessionShortcuts } = await import('../src/screens/session-commands')
  const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { isMacPlatform } = await import('../src/lib/platform-keys')
  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness

  // The engine's store: the saved choice survives the window, and a refusal leaves it as it was.
  let stored: unknown = { view: 'activity', activityOrder: 'last-activity' }
  let refuse = false
  const engine = new ScriptedEngine()
  engine.addSession('done', { summary: { lastActivityAtMs: Date.now() } })
  engine.addSession('stopped', { summary: { latestTurnStatus: 'interrupted', lastActivityAtMs: Date.now() } })
  engine.addSession('waiting', { summary: { pendingRequests: 1, lastActivityAtMs: 1 } })
  engine.addSession('running', { status: 'working', summary: { latestTurnStatus: 'working' } })
  engine.handlers.set('read_settings', () => ({
    sequence: engine.snapshot.sequence,
    settings: [{ key, value: stored }]
  }))
  engine.decide = (command) => {
    if (!isSidebarSave(command) || command.kind !== 'saveSetting') return
    if (refuse) return 'Settings storage is read-only.'
    stored = command.setting.value
    queueMicrotask(() => engine.emit({ kind: 'settingChanged', setting: command.setting }))
  }

  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  const app = await openRealController(engine)
  const { controller } = app
  await app.source.settingsStore.load()
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
    controller.source.providers?.read()
  )
  function Shortcuts() {
    useSessionShortcuts(controller, { selected: undefined, enabled: true, onToggleSidebar: () => undefined })
    return null
  }
  function Settings() {
    const [page, setPage] = React.useState<SettingsPageId>('sidebar')
    return (
      <SettingsScreen
        controller={controller}
        page={page}
        onPageChange={setPage}
        onClose={() => undefined}
        updateRequests={updateRequests}
      />
    )
  }
  const showPage = async (name: string) => {
    const pages = window.document.querySelectorAll<HTMLButtonElement>('nav[aria-label="Pages"] button')
    const page = [...pages].find((button) => button.textContent === name)
    assert.ok(page)
    await React.act(async () => page.click())
    await flush()
  }
  const press = (digit: string) =>
    React.act(async () => {
      window.dispatchEvent(
        new window.KeyboardEvent('keydown', { key: digit, metaKey: isMacPlatform, ctrlKey: !isMacPlatform })
      )
    })
  const toggle = () => container.querySelector<HTMLButtonElement>('button[aria-label="Activity view"]')!
  const sectionLabels = () =>
    // The picture in Settings → Sidebar has sections of its own.
    [...container.querySelectorAll('[data-slot="session-section"]:not([inert] *)')].map((node) =>
      node.getAttribute('aria-label')
    )
  const sidebarView = () => window.document.body.querySelector('button[aria-label^="View, "]')?.textContent
  const sidebarSaves = () =>
    engine.dispatched.flatMap((command) =>
      command.kind === 'saveSetting' && isSidebarSave(command) ? [command.setting.value] : []
    )
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <Shortcuts />
          <SidebarPane
            controller={controller}
            onRenameDone={() => undefined}
            onSelect={() => undefined}
            onNew={() => undefined}
            onAddProject={() => undefined}
            sessionActions={() => ({
              onRename: () => undefined,
              onTogglePin: () => undefined,
              onToggleUnread: () => undefined,
              onDelete: () => undefined
            })}
          />
          <Settings />
        </TooltipProvider>
      )
    })
    await flush()
    const startup = engine.dispatched.length

    // The saved choice is restored: Activity, by last activity, in the sidebar and in Settings.
    assert.equal(toggle().getAttribute('aria-pressed'), 'true')
    assert.equal(sectionLabels()[0], 'Working')
    assert.equal(sidebarView(), 'Activity')
    assert.equal(
      window.document.querySelector('[aria-label="Activity order"]'),
      null,
      'Settings no longer chooses the order; the view button does'
    )

    assert.equal(sidebarSaves().length, 0, 'opening a legacy choice never rewrites it')

    // ⌘1 shows Projects and saves it with the grouping kept.
    await press('1')
    assert.equal(toggle().getAttribute('aria-pressed'), 'false')
    await flush()
    assert.deepEqual(stored, { view: 'projects', activityGrouping: datesOnly, cards })
    assert.equal(sidebarView(), 'Projects', 'Settings agrees')

    await press('2')
    await flush()

    // The view button's right-click opens its options, which mark the saved order.
    await React.act(async () => {
      toggle().dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, clientX: 10, clientY: 10 }))
    })
    const checks = () => [...window.document.querySelectorAll<HTMLElement>('[role="menuitemcheckbox"]')].slice(0, 2)
    assert.deepEqual(
      checks().map((item) => [item.textContent, item.getAttribute('aria-checked')]),
      [
        ['Attention', 'false'],
        ['Last activity', 'true']
      ]
    )
    await React.act(async () => checks()[0]!.click())
    await flush()
    assert.equal(toggle().getAttribute('aria-pressed'), 'true')
    assert.deepEqual(sectionLabels(), ['Needs you', 'Working', 'Done', 'Today'])
    assert.deepEqual(
      checks().map((item) => item.getAttribute('aria-checked')),
      ['true', 'true']
    )
    assert.deepEqual(stored, { view: 'activity', activityGrouping: combined, cards })
    // Multiple changes use one menu and preserve the previous tick, even before the save returns.
    const pending = engine.hold((call) => call.name === 'dispatch' && isSidebarSave(call.args.command))
    await React.act(async () => checks()[1]!.click())
    await React.act(async () => checks()[0]!.click())
    assert.deepEqual(
      checks().map((item) => item.getAttribute('aria-checked')),
      ['false', 'false']
    )
    assert.deepEqual(sectionLabels(), ['Working', 'Done', 'Recent'])
    pending.release()
    await flush()
    assert.deepEqual(stored, { view: 'activity', activityGrouping: { attention: false, lastActivity: false }, cards })
    await React.act(async () => checks()[0]!.click())
    await React.act(async () => checks()[1]!.click())
    await flush()
    assert.deepEqual(sectionLabels(), ['Needs you', 'Working', 'Done', 'Today'])
    assert.deepEqual(stored, { view: 'activity', activityGrouping: combined, cards })
    const key = (target: EventTarget, name: string) =>
      React.act(async () => {
        target.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }))
      })
    await key(window.document.activeElement!, 'Escape')
    await flush()
    assert.equal(checks().length, 0)
    await press('2')
    await flush()
    assert.equal(sidebarSaves().length, 7, 'one save per change, none for the view already shown')

    // Settings → Sidebar places the harness mark and picks the card; the list follows at once.
    const row = () => container.querySelector('[data-session-row-id="running"]')!
    const markLeadsTitle = () => {
      const [mark, title] = ['[data-slot="provider-mark"]', '[data-slot="session-title"]'].map((selector) =>
        row().querySelector(selector)
      )
      assert.ok(mark && title)
      return Boolean(mark.compareDocumentPosition(title) & window.Node.DOCUMENT_POSITION_FOLLOWING)
    }
    assert.ok(markLeadsTitle())
    await key(window.document.querySelector('button[aria-label^="Harness icon, "]')!, 'Enter')
    const bottomRight = [...window.document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
      (item) => item.textContent === 'Bottom right'
    )!
    await React.act(async () => bottomRight.click())
    await flush()
    assert.equal(markLeadsTitle(), false)
    await React.act(async () =>
      window.document.querySelector<HTMLButtonElement>('[aria-label="Session cards"] [aria-label="Compact"]')!.click()
    )
    await flush()
    const chosen = { layout: 'compact', harness: 'end', computerNames: 'others' }
    assert.deepEqual(stored, { view: 'activity', activityGrouping: combined, cards: chosen })

    // A refused save shows the choice while it is pending, then returns to the saved one and says so.
    const savedMessage = () => window.document.body.textContent?.includes('All changes saved')
    refuse = true
    const held = engine.hold((call) => call.name === 'dispatch' && isSidebarSave(call.args.command))
    await React.act(async () => toggle().click())
    assert.equal(toggle().getAttribute('aria-pressed'), 'false', 'the choice shows at once')
    held.release()
    await flush()
    assert.equal(toggle().getAttribute('aria-pressed'), 'true', 'the last saved view is back')
    assert.equal(sidebarView(), 'Activity')
    assert.deepEqual(stored, { view: 'activity', activityGrouping: combined, cards: chosen })
    assert.match(
      controller.actionError ?? '',
      /^Settings storage is read-only\. The sidebar view could not be saved\. Your last saved choice is still in use\.$/
    )
    assert.match(window.document.body.textContent ?? '', /The sidebar view could not be saved/)
    assert.equal(savedMessage(), false, 'a refusal cannot also claim success')
    await showPage('Appearance')
    assert.match(window.document.body.textContent ?? '', /The sidebar view could not be saved/)
    assert.equal(savedMessage(), false, 'switching pages keeps the visible error consistent')
    await showPage('Sidebar')

    refuse = false
    await press('1')
    await flush()
    assert.equal(sidebarView(), 'Projects')
    assert.doesNotMatch(window.document.body.textContent ?? '', /The sidebar view could not be saved/)
    await press('2')
    await flush()

    assert.equal(controller.read().selected, undefined, 'switching selected no Session')
    assert.ok(
      engine.dispatched.slice(startup).every((command) => isSidebarSave(command)),
      'only the choices were saved; nothing was marked read'
    )
    await press('ArrowDown')
    await flush()
    assert.equal(controller.read().selected, 'waiting', 'next follows the combined sidebar, even for an old request')
    await key(toggle(), 'ArrowDown')
    for (const text of ['Status', 'Working']) {
      const item = [...window.document.querySelectorAll<HTMLElement>('[role^="menuitem"]')].find(
        (entry) => entry.textContent === text
      )!
      await React.act(async () => item.click())
    }
    await key(window.document.activeElement!, 'Escape')
    await flush()
    assert.deepEqual(sectionLabels(), ['Working'])
    const heading = container.querySelector<HTMLButtonElement>('[data-slot="session-section"] header button')!
    await React.act(async () => heading.click())
    assert.equal(container.querySelector('[data-session-row-id]'), null)
    await press('ArrowDown')
    await flush()
    assert.equal(controller.read().selected, 'waiting', 'navigation skips folded sections')
    await React.act(async () => heading.click())
    assert.equal(heading.getAttribute('aria-expanded'), 'true')
    await press('ArrowDown')
    await flush()
    assert.equal(controller.read().selected, 'running', 'navigation skips hidden Sessions')
  } finally {
    await React.act(async () => root.unmount())
    app.close()
  }

  // A new window reads the saved choice back.
  const reopened = await openRealController(engine)
  try {
    await reopened.source.settingsStore.load()
    assert.deepEqual(reopened.controller.source.sidebarPreferences?.read(), {
      view: 'activity',
      activityGrouping: combined,
      cards: { layout: 'compact', harness: 'end', computerNames: 'others' }
    })
  } finally {
    reopened.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})

test('saved Attention stays separate and an invalid flag leaves the other choice intact', async () => {
  const { sidebarPreferencesFromSetting } = await import('../src/app-source/sidebar-preferences-source')
  assert.deepEqual(sidebarPreferencesFromSetting({ activityOrder: 'attention' }).activityGrouping, {
    attention: true,
    lastActivity: false
  })
  assert.deepEqual(
    sidebarPreferencesFromSetting({ activityGrouping: { attention: false, lastActivity: 'bad' } }).activityGrouping,
    datesOnly
  )
})

test('Project orders survive a save, and the default order stores nothing', async () => {
  const { sidebarPreferencesFromSetting } = await import('../src/app-source/sidebar-preferences-source')
  const { withProjectSort } = await import('../src/lib/project-sort')
  const read = sidebarPreferencesFromSetting({ projectSort: { one: 'name', two: 'activity', three: 'bad' } })
  assert.deepEqual(read.projectSort, { one: 'name', two: 'activity' })
  assert.equal('projectSort' in sidebarPreferencesFromSetting({ projectSort: { three: 'bad' } }), false)
  const reset = withProjectSort(read.projectSort, 'one', 'created')
  assert.deepEqual(reset, { two: 'activity' })
  assert.equal(withProjectSort(reset, 'two', 'created'), undefined)
})

test('an accepted sidebar save does not undo a newer choice another window saved meanwhile', async () => {
  const { RealSidebarPreferences } = await import('../src/real-source/sidebar-preferences-source')
  let resolve: (receipt: CommandReceipt) => void = () => {}
  let ids = 0
  const preferences = new RealSidebarPreferences(
    () => new Promise<CommandReceipt>((done) => (resolve = done)),
    () => `command-${++ids}`
  )
  preferences.snapshot({ sequence: 1, settings: [] })
  const save = preferences.choose({ view: 'activity' })
  await setImmediate()
  // The store commits this save, then another window's: both events arrive before the receipt.
  preferences.setting(2, { view: 'activity', activityOrder: 'attention' })
  preferences.setting(3, { view: 'projects', activityOrder: 'last-activity' })
  resolve({ commandId: 'command-1', accepted: true, sessionId: null, turnId: null, projectId: null, error: null })
  await save
  assert.deepEqual(preferences.read(), { view: 'projects', activityGrouping: datesOnly, cards })
})
