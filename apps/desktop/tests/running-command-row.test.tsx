import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  BackgroundTask,
  EngineUpdate,
  HistoryItem,
  HistoryTextValue,
  SessionControl,
  SessionSummary,
  Snapshot,
  TurnOverview
} from '../src/generated/contracts'

/**
 * GEN-291 / GEN-264: a running command shows a low-Hz indicator while its Turn works, and
 * nothing in the conversation keeps a continuous loop once the work is no longer running: not
 * after the Turn settles, and not for a command that outlives its Turn as a background task.
 */
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type CallArgs = { sessionId?: string; taskId?: string }
type Engine = {
  snapshot: Snapshot
  addSession(id: string, options: { summary: Partial<SessionSummary>; status?: TurnOverview['status'] }): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  items: Map<string, HistoryItem[]>
  handlers: Map<string, (args: CallArgs) => unknown>
}
type Harness = {
  ScriptedEngine: new (snapshot: Partial<Snapshot>) => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
  settle(): Promise<void>
  historyItem(id: string, turnId: string, itemId: string, position: number, patch: Partial<HistoryItem>): HistoryItem
  textValue(id: string, preview: string): HistoryTextValue
}

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

/**
 * Tailwind's looping animations run at the display's rate for as long as they are drawn. The
 * motion rule allows none of them in the conversation (GEN-264): work in progress steps at a low
 * rate, and settled work stands still.
 */
const continuousLoops = (root: ParentNode) =>
  [...root.querySelectorAll('[class]')]
    .map((element) => element.getAttribute('class')!)
    .filter((className) => /(^|\s|:)animate-(spin|pulse|ping|bounce)(\s|$)/.test(className))
const runningMarks = (root: ParentNode) =>
  root.querySelectorAll('[data-slot="tool-line"][aria-busy="true"], [data-slot="pending-icon"]')

async function renderApp(t: TestContext) {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  window.HTMLElement.prototype.scrollTo = () => {}
  window.HTMLElement.prototype.scrollIntoView = () => {}
  window.matchMedia = (media) => ({
    matches: false,
    media,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => true
  })
  const globals = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    NodeFilter: window.NodeFilter,
    DOMRect: window.DOMRect,
    customElements: window.customElements,
    MutationObserver: window.MutationObserver,
    CustomEvent: window.CustomEvent,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: () => 0,
    cancelAnimationFrame: () => {},
    ResizeObserver: class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
    CSS: { escape: (value: string) => value.replaceAll('"', '\\"') },
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries(globals)) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const { act } = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  t.after(async () => {
    await act(async () => root.unmount())
    window.close()
    for (const [name, original] of previous) {
      if (original) Object.defineProperty(globalThis, name, original)
      else Reflect.deleteProperty(globalThis, name)
    }
  })
  return {
    container,
    act,
    render: (body: React.ReactNode) => act(async () => root.render(<TooltipProvider>{body}</TooltipProvider>))
  }
}

test('a running command steps while its Turn works and leaves no running mark once it has ended', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['codex'] })

  // A Claude command that runs inside its Turn, as in the owner's report.
  const claude = engine.addSession('claude', {
    status: 'working',
    summary: { workspace: '/projects/claude', provider: 'Claude' }
  })
  const claudeTurn = engine.latestTurn(claude.id)!
  const check = historyItem(claude.id, claudeTurn.id, 'check', 1, {
    kind: 'commandExecution',
    completed: false,
    work: {
      title: textValue('check:title', 'pnpm check --quick'),
      status: 'running',
      output: textValue('check:output', ''),
      outputDroppedBytes: 0,
      changeCount: 0,
      action: { kind: 'command', target: 'pnpm check --quick', intent: 'Run the everyday quick check' }
    }
  })
  engine.items.set(claudeTurn.id, [check])
  engine.changeTurn({ ...claudeTurn, itemCount: 2 })

  // A Codex background terminal: its command outlives the Turn that started it.
  const codex = engine.addSession('codex', {
    status: 'working',
    summary: { workspace: '/projects/codex', provider: 'Codex' }
  })
  const codexTurn = engine.latestTurn(codex.id)!
  const job: BackgroundTask = {
    id: 'job',
    turnId: codexTurn.id,
    itemId: 'serve',
    kind: 'command',
    label: 'npm run dev',
    startedAtMs: Date.now() - 12000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: false
  }
  engine.items.set(codexTurn.id, [
    historyItem(codex.id, codexTurn.id, 'serve', 1, {
      kind: 'commandExecution',
      completed: false,
      work: {
        title: textValue('serve:title', job.label),
        status: 'running',
        output: textValue('serve:output', ''),
        outputDroppedBytes: 0,
        changeCount: 0
      }
    })
  ])
  engine.changeTurn({ ...codexTurn, itemCount: 2 })
  engine.handlers.set(
    'read_session_control',
    ({ sessionId }) =>
      ({
        epoch: engine.snapshot.epoch,
        sequence: engine.snapshot.sequence,
        sessionId: sessionId!,
        summary: engine.snapshot.sessions.find((row) => row.id === sessionId)!,
        latestTurn: engine.latestTurn(sessionId!),
        runtimePresent: true,
        pendingRequests: []
      }) satisfies SessionControl
  )
  engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId === codex.id ? [job] : []
  }))
  engine.handlers.set('read_background_task_output', () => ({ tail: '', revision: 'running', droppedBytes: '0' }))

  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  const select = (id: string) =>
    ui.act(async () => {
      await app.controller.select(id)
      await settle()
    })
  const click = (target: HTMLElement) =>
    ui.act(async () => {
      target.click()
      await settle()
    })
  const turnElement = (id: string) => ui.container.querySelector<HTMLElement>(`[data-turn-id="${id}"]`)!
  const settleTurn = (turn: TurnOverview, status: TurnOverview['status'], session: SessionSummary) =>
    ui.act(async () => {
      engine.changeTurn({ ...engine.latestTurn(turn.sessionId)!, status, settledAtMs: Date.now() })
      engine.emit({ kind: 'sessionChanged', session: { ...session, latestTurnStatus: status } })
      await settle()
    })

  await t.test('a command running in a working Turn says what is running, never a continuous loop', async () => {
    await select(claude.id)
    const turn = turnElement(claudeTurn.id)
    const run = turn.querySelector<HTMLElement>('[data-slot="tool-run"]')!
    assert.match(run.textContent!, /Running a command/)
    assert.match(run.textContent!, /pnpm check --quick · Run the everyday quick check/)
    // The Turn's "Working for" line is its one working sign (GEN-282): the run's sentence stays still.
    const summary = run.querySelector<HTMLElement>('[data-slot="tool-run-summary"]')!
    assert.ok(summary.classList.contains('text-chat-foreground'))
    assert.equal(run.querySelector('[data-slot="pending-icon"]'), null)
    await click(run.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')!)
    assert.ok(
      run.querySelector('[data-slot="tool-line"][aria-busy="true"]'),
      'the opened command still says it is running'
    )
    assert.deepEqual(continuousLoops(turn), [])
  })

  await t.test('a command whose Turn ended keeps no running mark', async () => {
    await settleTurn(claudeTurn, 'interrupted', claude)
    const turn = turnElement(claudeTurn.id)
    // A settled Turn folds its work; open it to read the command row again.
    await click(turn.querySelector<HTMLButtonElement>('button[data-slot="turn-line"]')!)
    const run = turn.querySelector<HTMLElement>('[data-slot="tool-run"]')!
    assert.doesNotMatch(run.textContent!, /Running/)
    assert.match(run.textContent!, /Outcome unconfirmed/)
    const opener = run.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')
    if (opener) await click(opener)
    assert.equal(runningMarks(turn).length, 0)
    assert.deepEqual(continuousLoops(ui.container), [])
  })

  await t.test('a background command reads as still work, in and after its Turn', async () => {
    await select(codex.id)
    const turn = turnElement(codexTurn.id)
    const working = turn.querySelector<HTMLElement>('[data-background-task-id="job"]')!
    assert.ok(working.querySelector('[data-slot="working-ring"]'))
    assert.equal(runningMarks(turn).length, 0)
    assert.deepEqual(continuousLoops(turn), [])

    await settleTurn(codexTurn, 'completed', codex)
    const kept = ui.container.querySelector<HTMLElement>('[data-background-task-id="job"]')!
    assert.match(kept.textContent!, /running\s*\d+s/)
    assert.ok(kept.querySelector('[data-slot="working-ring"]'), 'the still ring marks the live task')
    assert.equal(runningMarks(ui.container).length, 0)
    assert.deepEqual(continuousLoops(ui.container), [])
  })
})
