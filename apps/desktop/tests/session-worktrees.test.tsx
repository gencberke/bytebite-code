import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  DraftState,
  EngineUpdate,
  Project,
  SessionDeletionPreview,
  SessionSummary,
  SessionWorktree,
  Snapshot,
  WorktreeDeletionPreview
} from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  snapshot: Snapshot
  dispatched: Command[]
  decide: (command: Command) => string | undefined
  handlers: Map<string, (args: Record<string, unknown>) => unknown>
  controls: Map<string, { checkout?: { label: string; isWorktree: boolean; detached: boolean } }>
  addSession(id: string, options?: { status?: string; summary?: Partial<SessionSummary> }): SessionSummary
  emit(update: EngineUpdate): void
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
  const type = async (input: HTMLInputElement, value: string) => {
    const setValue = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!
    await act(() => {
      setValue.call(input, value)
      input.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
  }
  const openSettings = () => act(() => button('Settings').click())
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
    type,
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

const worktree: SessionWorktree = {
  path: '/data/worktrees/ledger/bytebite-3f9a2c1d-5be0c7a91d2e4f60',
  name: 'bytebite-3f9a2c1d-5be0c7a91d2e4f60',
  commonDir: '/work/ledger/.git',
  subfolder: '',
  checkoutFolder: '/work/ledger',
  provenance: { kind: 'created', base: 'main', baseCommit: 'abc1234', branch: 'bytebite/3f9a2c1d' },
  state: 'ready'
}

function deletionPreview(patch: Partial<WorktreeDeletionPreview> = {}): SessionDeletionPreview {
  return {
    sessionId: 'wt',
    worktree: {
      path: worktree.path,
      name: worktree.name,
      branch: 'bytebite/3f9a2c1d',
      sharedWith: [],
      changed: 3,
      untracked: 2,
      locked: false,
      missing: false,
      unreadable: null,
      ...patch
    }
  }
}

async function openDeleteDialog(screen: Awaited<ReturnType<typeof mountScreen>>) {
  await screen.openMenu('wt')
  await screen.choose('Delete…')
  const dialog = screen.document.querySelector<HTMLElement>('[role="dialog"]')
  assert.ok(dialog, 'the delete dialog opens')
  return dialog
}

function worktreeSetup(preview: SessionDeletionPreview) {
  return (engine: Engine) => {
    engine.snapshot = { ...engine.snapshot, projects: [project] }
    engine.addSession('wt', {
      summary: { title: 'Review payments', projectId: project.id, workspace: worktree.path, worktree }
    })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.handlers.set('preview_session_deletion', () => preview)
  }
}

test('deleting a Session in a worktree removes the worktree only when the user ticks it, and reports a removal Git refused', async () => {
  const screen = await mountScreen(worktreeSetup(deletionPreview()))
  const { engine, document } = screen
  try {
    const dialog = await openDeleteDialog(screen)
    const box = dialog.querySelector<HTMLButtonElement>('[role="checkbox"]')
    assert.ok(box, 'removal is offered')
    const { isMacPlatform } = await import('../src/lib/platform-keys')
    await screen.act(() => {
      box.focus()
      box.dispatchEvent(
        new screen.window.KeyboardEvent('keydown', {
          key: 'b',
          bubbles: true,
          cancelable: true,
          metaKey: isMacPlatform,
          ctrlKey: !isMacPlatform
        })
      )
    })
    assert.deepEqual(screen.rowIds(), ['wt'], 'the sidebar shortcut cannot hide the Session behind Delete')
    assert.equal(box.getAttribute('aria-checked'), 'false', 'off by default')
    assert.match(dialog.textContent ?? '', new RegExp(`Also remove the worktree${worktree.name}`))
    assert.doesNotMatch(
      dialog.textContent ?? '',
      /will be lost|stays/,
      'no warning or branch note while removal is off'
    )

    await screen.act(() => box.click())
    assert.equal(box.getAttribute('aria-checked'), 'true')
    assert.match(dialog.textContent ?? '', /The branch bytebite\/3f9a2c1d stays\./)
    assert.match(dialog.textContent ?? '', /3 changed files and 2 untracked files will be lost\./)
    await screen.act(() => screen.button('Delete and remove worktree').click())
    const deletes = engine.dispatched.filter((command) => command.kind === 'deleteSession')
    assert.deepEqual(
      deletes.map((command) => command.kind === 'deleteSession' && [command.sessionId, command.removeWorktree]),
      [['wt', true]]
    )

    await screen.act(() =>
      engine.emit({
        kind: 'worktreeRemoval',
        outcome: {
          sessionId: 'wt',
          name: worktree.name,
          path: worktree.path,
          removed: false,
          message: 'Git refused: the worktree is locked.'
        }
      })
    )
    assert.match(
      document.body.textContent ?? '',
      new RegExp(`Could not remove ${worktree.name}\\. Git refused: the worktree is locked\\.`)
    )
  } finally {
    await screen.close()
  }
})

test('a worktree another Session uses is named and kept, with no removal offered', async () => {
  const screen = await mountScreen(worktreeSetup(deletionPreview({ sharedWith: ['Fix refunds'] })))
  const { engine } = screen
  try {
    const dialog = await openDeleteDialog(screen)
    assert.equal(dialog.querySelector('[role="checkbox"]'), null)
    assert.match(dialog.textContent ?? '', /“Fix refunds” also uses this worktree, so it stays\./)
    await screen.act(() => screen.button('Delete').click())
    const deletes = engine.dispatched.filter((command) => command.kind === 'deleteSession')
    assert.deepEqual(
      deletes.map((command) => command.kind === 'deleteSession' && command.removeWorktree),
      [false]
    )
  } finally {
    await screen.close()
  }
})

test('the New session headline chooses an existing or a new worktree, and the draft keeps the choice', async () => {
  let branchReads = 0
  const screen = await mountScreen((engine) => {
    engine.snapshot = {
      ...engine.snapshot,
      projects: [project],
      draft: {
        ...engine.snapshot.draft!,
        workspace: project.root,
        projectId: project.id,
        checkout: { label: 'main', isWorktree: false, detached: false }
      }
    }
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    engine.handlers.set('read_worktrees', () => ({
      worktrees: [
        { path: '/work/ledger-review', name: 'ledger-review', branch: 'review', commit: 'abc1234', locked: false }
      ],
      checkoutBranch: 'main',
      unavailable: null
    }))
    // As the engine does: the draft's branches are its folder's, whatever worktree is chosen.
    const branchesOf: Record<string, { current: string; names: string[] }> = {
      [project.root]: { current: 'main', names: ['main', 'release', 'feature/ledger'] },
      '/work/ledger-review': { current: 'review', names: ['review'] }
    }
    engine.handlers.set('read_branches', () => {
      branchReads++
      const workspace = engine.snapshot.draft!.workspace
      const { current, names } = branchesOf[workspace]!
      return {
        workspace,
        current,
        branches: names.map((name) => ({ name, current: name === current, worktree: null })),
        unavailable: null
      }
    })
    let revision = 1
    engine.decide = (command) => {
      const draft = engine.snapshot.draft!
      let next: DraftState | undefined
      if (command.kind === 'configure') next = { ...draft, workspace: command.workspace, projectId: command.projectId }
      if (command.kind === 'chooseDraftWorkspace') {
        if (command.expectedDraftRevision !== draft.workModeRevision) return 'New session changed.'
        next = { ...draft, workspaceChoice: command.choice }
      }
      if (next) {
        engine.snapshot.draft = { ...next, workModeRevision: `r${++revision}` }
        engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
      }
      return undefined
    }
  })
  const { engine, document, window } = screen
  try {
    const heading = () => document.querySelector('[data-slot="new-session"] h1')?.textContent ?? ''
    const trigger = () => document.querySelector<HTMLButtonElement>('[data-slot="headline-workspace"]')
    const openWorkspaceMenu = async () => {
      const button = trigger()
      assert.ok(button, 'the headline checkout opens the workspace menu')
      await screen.act(() =>
        button.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
      )
    }
    const choices = () => engine.dispatched.filter((command) => command.kind === 'chooseDraftWorkspace')
    const flushMenu = () => screen.flush()
    assert.match(heading(), /on main\?$/)

    await openWorkspaceMenu()
    const existing = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find((item) =>
      item.textContent?.startsWith('ledger-review')
    )
    assert.ok(existing, 'the menu lists the linked worktree')
    assert.ok(document.body.textContent?.includes('Work on main in the project folder.'))
    await screen.act(() => existing.focus())
    await screen.keydown(existing, 'Enter')
    assert.deepEqual(
      choices().map((command) => command.kind === 'chooseDraftWorkspace' && command.choice),
      [{ kind: 'existingWorktree', path: '/work/ledger-review' }]
    )
    assert.match(heading(), /using ledger-review\?$/)

    // With the existing worktree chosen, Current checkout still offers the project checkout's branches.
    await openWorkspaceMenu()
    const submenuOf = (label: string) => {
      const trigger = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((item) =>
        item.textContent?.startsWith(label)
      )
      assert.ok(trigger, `the menu offers ${label}`)
      return trigger
    }
    const openSubmenu = async (label: string) => {
      const trigger = submenuOf(label)
      await screen.act(() => trigger.focus())
      await screen.keydown(trigger, 'ArrowRight')
    }
    const options = () =>
      [...document.querySelectorAll<HTMLElement>('[role="option"]')].map((option) => option.textContent ?? '')
    await openSubmenu('Current checkout')
    assert.deepEqual(
      options().map((text) => text.trim()),
      ['main', 'release', 'feature/ledger'],
      "the project checkout's branches, not the worktree's"
    )
    await screen.keydown(document.activeElement!, 'Escape')
    await flushMenu()

    // New worktree's base list starts at the project checkout's branch and takes another one.
    await openWorkspaceMenu()
    await openSubmenu('New worktree')
    const bases = options()
    assert.deepEqual(
      bases.map((text) => text.replace('current', '').trim()),
      ['main', 'release', 'feature/ledger']
    )
    assert.match(bases[0]!, /current$/)
    const release = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find(
      (option) => option.textContent === 'release'
    )
    assert.ok(release, 'the base list offers release')
    await screen.act(() => release.click())
    const last = choices().at(-1)
    assert.deepEqual(last?.kind === 'chooseDraftWorkspace' ? last.choice : undefined, {
      kind: 'newWorktree',
      base: 'release'
    })
    assert.match(heading(), /using a new worktree from release\?$/)
    // Branches are read once per opening, not on every render.
    assert.equal(branchReads, 3)
  } finally {
    await screen.close()
  }
})

test('where the platform cannot make worktrees, the New session headline offers none', async () => {
  const reason = 'Worktrees are not available on Windows yet.'
  const screen = await mountScreen((engine) => {
    engine.snapshot = {
      ...engine.snapshot,
      projects: [project],
      draft: {
        ...engine.snapshot.draft!,
        workspace: project.root,
        projectId: project.id,
        checkout: { label: 'main', isWorktree: false, detached: false },
        worktreesUnavailable: reason
      }
    }
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    // As the engine answers there: no list, with the same reason.
    engine.handlers.set('read_worktrees', () => ({ worktrees: [], checkoutBranch: null, unavailable: reason }))
    engine.handlers.set('read_branches', () => ({
      workspace: project.root,
      current: 'main',
      branches: [{ name: 'main', current: true, worktree: null }],
      unavailable: null
    }))
  })
  const { document, window } = screen
  try {
    const trigger = document.querySelector<HTMLButtonElement>('[data-slot="headline-workspace"]')
    assert.ok(trigger, 'the headline still names the checkout')
    await screen.act(() =>
      trigger.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
    )
    const items = [...document.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemradio"]')].map(
      (item) => item.textContent ?? ''
    )
    assert.ok(
      items.some((text) => text.startsWith('Current checkout')),
      'Current checkout is still offered'
    )
    assert.ok(!items.some((text) => text.includes('worktree')), `no worktree is offered: ${JSON.stringify(items)}`)
    assert.ok(!document.body.textContent?.includes('New worktree'))
    assert.equal(screen.engine.dispatched.filter((command) => command.kind === 'chooseDraftWorkspace').length, 0)
  } finally {
    await screen.close()
  }
})

test('Session details read the checkout of a new worktree once Git has made it', async () => {
  const screen = await mountScreen((engine) => {
    engine.snapshot = { ...engine.snapshot, projects: [project] }
    engine.addSession('wt', {
      status: 'working',
      summary: {
        title: 'Review payments',
        projectId: project.id,
        workspace: worktree.path,
        worktree: { ...worktree, state: 'provisioning' }
      }
    })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine, document } = screen
  try {
    await screen.act(() => void app.controller.select('wt'))
    // Git made the worktree: the engine marks the binding ready, and a control read now has its checkout.
    const ready = { ...engine.snapshot.sessions[0]!, worktree }
    engine.snapshot = { ...engine.snapshot, sessions: [ready] }
    engine.controls.set('wt', { checkout: { label: 'bytebite/3f9a2c1d', isWorktree: true, detached: false } })
    await screen.act(() => engine.emit({ kind: 'sessionChanged', session: ready }))
    await screen.act(() => screen.button('Session details').click())
    const details = document.querySelector<HTMLElement>('[aria-label="Session details"][role="dialog"]')
    assert.ok(details, 'Session details open')
    assert.match(details.textContent ?? '', new RegExp(worktree.name))
    assert.match(details.textContent ?? '', /bytebite\/3f9a2c1d/)
    assert.doesNotMatch(details.textContent ?? '', /Worktree folder is unavailable/)
  } finally {
    await screen.close()
  }
})

test('Session details say a worktree is being created or was not created, never "No Git"', async () => {
  const creating = { ...worktree, state: 'provisioning' as const }
  const screen = await mountScreen((engine) => {
    engine.snapshot = { ...engine.snapshot, projects: [project] }
    engine.addSession('wt', {
      status: 'working',
      summary: { title: 'Review payments', projectId: project.id, workspace: worktree.path, worktree: creating }
    })
    // Git has already put a checkout in the folder, but the binding is not ready: no branch to show
    // or switch until the engine says the worktree is the Session's.
    engine.controls.set('wt', { checkout: { label: 'bytebite/3f9a2c1d', isWorktree: true, detached: false } })
    engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
  })
  const { app, engine, document } = screen
  try {
    await screen.act(() => void app.controller.select('wt'))
    const details = async () => {
      await screen.act(() => screen.button('Session details').click())
      const dialog = document.querySelector<HTMLElement>('[aria-label="Session details"][role="dialog"]')
      assert.ok(dialog, 'Session details open')
      const text = dialog.textContent ?? ''
      await screen.keydown(dialog, 'Escape')
      return text
    }
    const whileCreating = await details()
    assert.match(whileCreating, /Creating worktree…/)
    assert.doesNotMatch(whileCreating, /No Git|bytebite\/3f9a2c1d/)

    // Creation failed: the binding is `notCreated` until the next message makes it again.
    const failed = { ...engine.snapshot.sessions[0]!, worktree: { ...worktree, state: 'notCreated' as const } }
    engine.snapshot = { ...engine.snapshot, sessions: [failed] }
    await screen.act(() => engine.emit({ kind: 'sessionChanged', session: failed }))
    const afterFailure = await details()
    assert.match(afterFailure, /Worktree not created/)
    assert.doesNotMatch(afterFailure, /No Git|bytebite\/3f9a2c1d/)
  } finally {
    await screen.close()
  }
})
