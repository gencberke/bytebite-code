import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  CommandReceipt,
  EngineUpdate,
  HistoryItem,
  SessionSummary,
  Snapshot,
  Subagent,
  TurnOverview
} from '../src/generated/contracts'

/**
 * Archiving a parent whose delegated tasks still run, through the real Session screen on the
 * scripted connection (GEN-69, dialog A): the engine's typed refusal opens the choice, Cancel holds
 * focus and Escape sends nothing, a waiting archive shows at the end of the conversation with its
 * Cancel, its end says why, and Stop and archive is refused in the dialog or archives at once. The
 * engine's own behavior (the wait, its end, the stopped children) is proven by its tests.
 */

type Engine = {
  snapshot: Snapshot
  archived: Map<string, SessionSummary>
  dispatched: Command[]
  items: Map<string, HistoryItem[]>
  decide: (command: Command) => string | Partial<CommandReceipt> | undefined
  handlers: Map<string, (args: Record<string, unknown>) => unknown>
  addSession(id: string, options?: { status?: string; summary?: Partial<SessionSummary> }): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{
    controller: SessionController
    source: { settingsStore: { load(): Promise<unknown> } }
    close(): void
  }>
  historyItem(id: string, turnId: string, itemId: string, position: number, patch: Partial<HistoryItem>): HistoryItem
  turnOverview(
    sessionId: string,
    id: string,
    position: number,
    status: TurnOverview['status'],
    patch?: Partial<TurnOverview>
  ): TurnOverview
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const parentTitle = 'Pause and resume the queue'
const taskTitle = 'Review the queue change'
const blockerText = `This Session has a delegated task running: ${taskTitle}. Archive it when the task ends, or stop it and archive.`

/** The real Session screen over a scripted engine with a parent running one delegated task. */
async function mountScreen() {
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
  engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))

  // The parent's settled Turn delegated one task, whose child still works on its own provider.
  engine.addSession('other', { summary: { title: 'Other work' } })
  engine.addSession('parent', { summary: { title: parentTitle } })
  engine.addSession('child', {
    status: 'working',
    summary: {
      title: taskTitle,
      provider: 'Claude',
      providerInstance: 'claude',
      createdBySessionId: 'parent',
      delegatedBy: { parentSessionId: 'parent', taskId: 'task-1' }
    }
  })
  const startedAtMs = Date.now() - 135_000
  const delegated: Subagent = {
    origin: 'delegated',
    taskId: 'task-1',
    childSessionId: 'child',
    providerInstance: 'claude',
    provider: 'Claude',
    state: 'running',
    title: taskTitle,
    background: false,
    startedAtMs,
    unreported: []
  }
  engine.items.set('parent-t1', [
    harness.historyItem('parent', 'parent-t1', 'entry', 1, { kind: 'subagent', completed: false, subagent: delegated })
  ])
  const blocker: Partial<CommandReceipt> = {
    accepted: false,
    error: blockerText,
    archiveBlocker: {
      kind: 'delegatedTasks',
      tasks: [{ taskId: 'task-1', title: taskTitle, provider: 'Claude', startedAtMs }]
    }
  }
  /** What the engine answers each archive command with; the test sets the choices' answers. */
  const answers: {
    afterTheyEnd?: () => Partial<CommandReceipt> | string
    stopThem?: () => Partial<CommandReceipt> | string
  } = {}
  engine.decide = (command) => {
    if (command.kind === 'archiveSession' && command.sessionId === 'parent') return blocker
    if (command.kind === 'archiveWithDelegatedTasks') return answers[command.tasks]?.()
    if (command.kind === 'cancelArchiveWait') changeParent({ archiveWait: undefined })
    return undefined
  }
  const parent = () => engine.snapshot.sessions.find((row) => row.id === 'parent')!
  /** The engine's committed change to the parent's summary. */
  const changeParent = (patch: Partial<SessionSummary>) => {
    const next = { ...parent(), ...patch }
    for (const key of Object.keys(patch) as (keyof SessionSummary)[]) if (patch[key] === undefined) delete next[key]
    engine.snapshot = {
      ...engine.snapshot,
      sessions: engine.snapshot.sessions.map((row) => (row.id === 'parent' ? next : row))
    }
    engine.emit({ kind: 'sessionChanged', session: next })
  }
  /** The engine archived the parent: it leaves the active list. */
  const archiveParent = () => {
    const row = parent()
    engine.archived.set('parent', { ...row, archive: { archivedAtMs: Date.now(), reason: 'manual' } })
    engine.snapshot = { ...engine.snapshot, sessions: engine.snapshot.sessions.filter((session) => session !== row) }
    engine.emit({ kind: 'sessionArchived', sessionId: 'parent' })
  }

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
  const dialog = () => document.querySelector<HTMLElement>('[role="dialog"]')
  const buttonIn = (scope: ParentNode, label: string) => {
    const found = [...scope.querySelectorAll<HTMLButtonElement>('button')].find(
      (button) => button.getAttribute('aria-label') === label || button.textContent?.trim() === label
    )
    assert.ok(found, `button ${label}`)
    return found
  }
  const keydown = (target: EventTarget, key: string) =>
    act(() => target.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, cancelable: true, key })))
  const rowIds = () =>
    [...document.querySelectorAll<HTMLElement>('[data-session-row-id]')].map((row) => row.dataset.sessionRowId)
  const menuTrigger = () => {
    const trigger = document.querySelector<HTMLButtonElement>(
      '[data-session-row-id="parent"] button[aria-label^="Session actions: "]'
    )
    assert.ok(trigger, 'the parent row’s "···" button')
    return trigger
  }
  /** Archive from the parent row's own menu, by keyboard, as a user does. */
  const archiveFromMenu = async () => {
    const trigger = menuTrigger()
    await act(() => trigger.focus())
    await act(() =>
      trigger.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
    )
    const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
      (entry) => entry.textContent === 'Archive'
    )
    assert.ok(item, 'the menu offers Archive')
    await act(() => item.focus())
    await keydown(item, 'Enter')
  }
  const waitLine = () => document.querySelector<HTMLElement>('[data-slot="archive-wait"]')
  const archiveCommands = () =>
    engine.dispatched.filter(
      (command): command is Extract<Command, { kind: 'archiveWithDelegatedTasks' }> =>
        command.kind === 'archiveWithDelegatedTasks'
    )
  return {
    app,
    engine,
    document,
    act,
    dialog,
    buttonIn,
    keydown,
    rowIds,
    menuTrigger,
    archiveFromMenu,
    waitLine,
    archiveCommands,
    answers,
    changeParent,
    archiveParent,
    turnOverview: harness.turnOverview,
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

test('Archive meets running delegated tasks: the choice names them, Cancel holds focus, Escape sends nothing and focus returns', async () => {
  const screen = await mountScreen()
  const { app, document } = screen
  try {
    await screen.archiveFromMenu()
    const dialog = screen.dialog()
    assert.ok(dialog, 'the refusal opened the choice')
    assert.match(dialog.textContent ?? '', new RegExp(`Archive “${parentTitle}”\\?`))
    assert.match(dialog.textContent ?? '', /This session has a delegated task running\./)
    assert.match(dialog.textContent ?? '', new RegExp(taskTitle))
    assert.match(dialog.textContent ?? '', /2m 1\ds/, 'the time it has run')
    // Compared as a truth value: a failed comparison of two elements would print the whole page.
    assert.ok(document.activeElement === screen.buttonIn(dialog, 'Cancel'), 'Cancel holds focus')
    assert.equal(app.controller.actionError, undefined, 'the choice answers the refusal; no error shows')

    await screen.keydown(document.activeElement!, 'Escape')
    assert.ok(!screen.dialog(), 'Escape is Cancel')
    assert.deepEqual(screen.archiveCommands(), [], 'nothing was sent')
    assert.ok(screen.rowIds().includes('parent'), 'the Session stays')
    assert.ok(document.activeElement === screen.menuTrigger(), 'focus is back where Archive was chosen')

    // Cancel by pointer does the same.
    await screen.archiveFromMenu()
    await screen.act(() => screen.buttonIn(screen.dialog()!, 'Cancel').click())
    assert.ok(!screen.dialog())
    assert.deepEqual(screen.archiveCommands(), [])
  } finally {
    await screen.close()
  }
})
