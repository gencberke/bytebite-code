import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type { QuestionRequest } from '../src/app-source/conversation-source'
import type {
  ApprovalRequest,
  BackgroundTask,
  EngineUpdate,
  HistoryItem,
  HistoryTextValue,
  SessionControl,
  SessionSummary,
  Snapshot,
  Subagent,
  TurnOverview
} from '../src/generated/contracts'

/**
 * A provider's own subagents through the real app (GEN-308): each child is one compact line in
 * the Turn that launched it, its own work is read by the child in the side panel's Subagents tab,
 * the Session popover counts them, and the provider task that carries one is never a background
 * task.
 */

const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type CallArgs = {
  sessionId?: string
  taskId?: string
  childItemId?: string
  list?: boolean
  window?: { kind: string; anchorId?: string }
}
type EngineCall = { name: string; args: CallArgs }
type Engine = {
  hold(match: (call: EngineCall) => boolean): { release(): void }
  fail(match: (call: EngineCall) => boolean, error: unknown): () => void
  snapshot: Snapshot
  addSession(
    id: string,
    options: { summary: Partial<SessionSummary>; turns?: number; status?: TurnOverview['status'] }
  ): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  items: Map<string, HistoryItem[]>
  handlers: Map<string, (args: CallArgs) => unknown>
  calls: EngineCall[]
}
type Harness = {
  ScriptedEngine: new (snapshot: Partial<Snapshot>) => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
  settle(): Promise<void>
  historyItem(id: string, turnId: string, itemId: string, position: number, patch: Partial<HistoryItem>): HistoryItem
  textValue(id: string, preview: string): HistoryTextValue
}

type Fiber = {
  tag: number
  type: unknown
  flags: number
  memoizedProps: Record<string, unknown> | null
  child: Fiber | null
  sibling: Fiber | null
}
const PERFORMED_WORK = 1
const FUNCTION_TAGS = new Set([0, 11, 14, 15])
/**
 * Renders are read from React's commits through the DevTools hook, so a test names components,
 * not how they subscribe. React keeps the first hook it sees: commits go to the test recording.
 */
let recordCommit: ((fiber: Fiber) => void) | undefined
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

/** Records each function component that rendered, with its props, until the test ends. */
function recordRenders(t: TestContext) {
  // A fiber rendered in a commit when it performed work and is not the object the last commit
  // already held (subtrees React skips keep their previous fibers, flags included).
  let previous = new Set<Fiber>()
  const renders: Array<{ name: string; props: Record<string, unknown> | null }> = []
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
      renders.push({ name: type?.displayName ?? type?.name ?? type?.type?.name ?? '?', props: fiber.memoizedProps })
    }
    previous = seen
  }
  t.after(() => {
    recordCommit = undefined
  })
  return renders
}

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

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
    HTMLButtonElement: window.HTMLButtonElement,
    HTMLInputElement: window.HTMLInputElement,
    HTMLTextAreaElement: window.HTMLTextAreaElement,
    KeyboardEvent: window.KeyboardEvent,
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
    IS_REACT_ACT_ENVIRONMENT: true,
    __REACT_DEVTOOLS_GLOBAL_HOOK__: renderHook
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
    document: window.document,
    container,
    act,
    render: (body: React.ReactNode) => act(async () => root.render(<TooltipProvider>{body}</TooltipProvider>))
  }
}

const subagent = (fields: Partial<Subagent> & Pick<Subagent, 'title' | 'state'>): Subagent => ({
  background: false,
  startedAtMs: Date.now() - 64_000,
  unreported: [],
  ...fields
})

test('a subagent is one line in its Turn and opens its own work in the Subagents tab', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['reader'] })
  const session = engine.addSession('reader', {
    status: 'working',
    summary: { workspace: '/projects/reader', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const item = (id: string, position: number, patch: Partial<HistoryItem>) =>
    historyItem(session.id, turn.id, id, position, patch)
  engine.items.set(turn.id, [
    item('ping', 1, {
      kind: 'subagent',
      completed: false,
      subagent: subagent({
        title: 'Ping',
        role: 'Explore',
        model: 'sonnet',
        state: 'running',
        background: true,
        progress: 'Running cargo test',
        lastMessage: `Checking [main.rs](https://example.org/${'x'.repeat(250)}) ${'a'.repeat(222)}😀more`,
        brief: 'Investigate the reader.'
      })
    }),
    item('pong', 2, {
      kind: 'subagent',
      subagent: subagent({ title: 'Pong', state: 'failed', failure: 'Pong crashed.', endedAtMs: Date.now() - 4000 })
    }),
    item('ping-read', 3, {
      kind: 'tool',
      childItemId: 'ping',
      work: {
        title: textValue('ping-read:title', 'Read reader.rs'),
        status: 'succeeded',
        output: textValue('ping-read:output', ''),
        outputDroppedBytes: 0,
        changeCount: 0
      }
    }),
    item('ping-text', 4, { childItemId: 'ping', text: textValue('ping-text:text', 'The reader stops at line 88.') })
  ])
  const approval: ApprovalRequest = {
    question: null,
    id: 'child-approval',
    turnId: turn.id,
    providerReference: 'request-1',
    itemId: null,
    title: 'Run this command?',
    subject: 'cargo test',
    isCommand: true,
    reason: '',
    scope: '',
    details: '',
    options: [{ id: 'allow', label: 'Allow', detail: '' }],
    status: 'pending',
    selectedOption: null,
    responseSubmitted: false,
    uncertain: false,
    childItemId: 'ping',
    childTitle: 'Ping'
  }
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
        pendingRequests: sessionId === session.id ? [approval] : []
      }) satisfies SessionControl
  )
  // Claude carries a background child as an agent task; it is the child, never a task of its own.
  const carrier: BackgroundTask = {
    id: 'carrier',
    turnId: turn.id,
    itemId: 'ping',
    kind: 'agent',
    label: 'Ping',
    startedAtMs: Date.now() - 64_000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: false
  }
  engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId === session.id ? [carrier] : []
  }))

  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  const click = (target: Element) =>
    ui.act(async () => {
      ;(target as HTMLElement).click()
      await settle()
    })
  const turnElement = () => ui.container.querySelector(`[data-turn-id="${turn.id}"]`)!
  const row = (id: string) => turnElement().querySelector(`[data-slot="child-work-row"][data-child-id="${id}"]`)!

  const group = turnElement().querySelector('[data-slot="child-work-group"]')!
  assert.ok(group, 'children launched together share one header')
  assert.match(group.textContent!, /2 subagents/)
  assert.match(group.textContent!, /1 awaiting approval/, 'a child with a pending Request waits')
  assert.match(row('ping').textContent!, /Explore/, 'a reported role still identifies the child')
  assert.match(row('ping').textContent!, /awaiting approval/)
  assert.doesNotMatch(row('ping').textContent!, /Checking main/, 'what it waits for stands in place of its work')
  assert.match(row('pong').textContent!, /failed/)
  assert.doesNotMatch(row('pong').textContent!, /Pong crashed/, 'the reason is read in the panel')
  assert.equal(row('ping').querySelector('[aria-expanded]'), null, 'a line never opens in place')
  assert.equal(
    row('ping').querySelector('button')!.getAttribute('aria-label'),
    null,
    'a line is named by what it shows, its state included'
  )
  assert.doesNotMatch(turnElement().textContent!, /line 88|Read reader/, "a child's work is not the parent's")
  assert.equal(turnElement().querySelector('[data-background-task-id]'), null, 'the carrier task is no task row')
  assert.match(ui.container.textContent!, /Ping: Run this command\? cargo test/, "the child's Request names the child")
  const activityReads = () => engine.calls.filter(({ name }) => name === 'read_subagent_activity')
  assert.equal(activityReads().length, 0, 'no child work is read until a child opens')

  await click(row('ping').querySelector('button')!)
  const panel = () => ui.container.querySelector('[data-slot="side-panel"]')!
  assert.ok(panel(), 'the line opens the side panel')
  assert.match(panel().textContent!, /Subagents/, 'in its Subagents tab')
  const detail = panel().querySelector('[data-slot="child-work-panel"][data-child-id="ping"]')!
  assert.ok(detail, "on that child's detail")
  assert.match(detail.querySelector('dl')!.getAttribute('title')!, /Model · sonnet\nEffort · Not reported/)
  assert.deepEqual(
    activityReads().map(({ args }) => args.childItemId),
    ['ping'],
    "the child's own work is read by the child"
  )
  assert.match(detail.textContent!, /The reader stops at line 88\./)
  assert.equal(
    [...detail.querySelectorAll('button')].some((button) => /Stop/.test(button.textContent!)),
    false,
    "a subagent stops through its parent's Stop, as in its provider's app"
  )
  assert.match(detail.textContent!, /awaiting approval/, 'the detail says its state in words')
  assert.ok(row('ping').querySelector('[data-current]'), 'its line reads as the one open')

  await click(detail.querySelector('button[aria-label="Back to subagents"]')!)
  const list = panel().querySelector('[data-slot="subagents-panel"]')!
  assert.match(list.textContent!, /1 waiting/)
  assert.match(list.textContent!, /1 failed/)
  const ping = list.querySelector('button[data-child-id="ping"]')!
  const pong = list.querySelector('button[data-child-id="pong"]')!
  assert.match(ping.textContent!, /Awaiting approval/)
  assert.match(ping.textContent!, /sonnet/, 'the child model stays visible beside a pending request')
  assert.match(pong.textContent!, /Claude Code/, 'a child without a model identifies its provider')
  assert.doesNotMatch(pong.textContent!, /sonnet/, 'another child’s model cannot fill the gap')
  assert.doesNotMatch(list.textContent!, /Checking main\.rs|Investigate the reader|Pong crashed/)
  assert.equal(row('ping').querySelector('[data-current]'), null)
  await click(ping)
  assert.match(list.textContent!, /Checking main\.rs/)
  assert.equal(ping.getAttribute('aria-expanded'), 'true')
  await click(pong)
  assert.equal(ping.getAttribute('aria-expanded'), 'false')
  assert.doesNotMatch(list.textContent!, /Checking main\.rs/)
  assert.match(list.textContent!, /Pong crashed\./)
  assert.equal(activityReads().length, 1, 'inline reports never fetch individual histories')
  await click([...list.querySelectorAll('button')].find((button) => button.textContent === 'View activity')!)
  const back = panel().querySelector<HTMLElement>('button[aria-label="Back to subagents"]')!
  assert.equal(ui.document.activeElement, back, 'a detail opened from the list takes focus on Back')
  await click(back)
  assert.equal(
    ui.document.activeElement?.getAttribute('data-child-id'),
    'pong',
    'Back returns focus to the row of the child it showed'
  )

  const restored = panel().querySelector('button[data-child-id="pong"]')!
  assert.equal(restored.getAttribute('aria-expanded'), 'true')
  await click(restored)
  assert.doesNotMatch(panel().textContent!, /Pong crashed|View activity/)

  await click(ui.container.querySelector('button[aria-label^="Session details"]')!)
  const inspector = ui.document.querySelector('[role="dialog"][aria-label="Session details"]')!
  assert.doesNotMatch(inspector.textContent!, /Background tasks/, 'the carrier task is not a background task')
  const counts = inspector.querySelector('button[aria-label="Open Subagents, 1 active · 1 done"]')!
  assert.ok(counts, 'the popover counts the subagents next to Changes')
  await click(counts)
  assert.ok(panel().querySelector('[data-slot="subagents-panel"]'), 'and opens their list')

  await ui.act(async () => {
    engine.changeTurn({ ...engine.latestTurn(session.id)!, status: 'completed', settledAtMs: Date.now() })
    await settle()
  })
  const kept = turnElement().querySelectorAll('[data-slot="child-work-row"][data-child-id="ping"]')
  assert.equal(kept.length, 1, 'a child still running after its Turn shows once')
  assert.equal(kept[0]!.closest('[data-slot="turn-work"]'), null, 'below the folded work')
  assert.equal(ui.container.querySelector('[data-background-task-id]'), null, 'and never as a background task')
})

test('children launched after the Session opened join its list, and their carrier stays a child', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['late'] })
  const session = engine.addSession('late', {
    status: 'working',
    summary: { workspace: '/projects/late', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  let tasks: BackgroundTask[] = []
  engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId === session.id ? tasks : []
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  assert.ok(
    engine.calls.some(({ name }) => name === 'read_session_subagents'),
    'the Session read its (still empty) subagents'
  )
  // The provider launches a background child only now, and carries it as an agent task.
  const pong = historyItem(session.id, turn.id, 'pong', 1, {
    kind: 'subagent',
    completed: false,
    subagent: subagent({ title: 'Pong', state: 'running', background: true })
  })
  const carrier: BackgroundTask = {
    id: 'carrier',
    turnId: turn.id,
    itemId: 'pong',
    kind: 'agent',
    label: 'Pong',
    startedAtMs: Date.now() - 1000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: true
  }
  await ui.act(async () => {
    engine.items.set(turn.id, [pong])
    engine.emit({ kind: 'itemChanged', sessionId: session.id, item: pong })
    tasks = [carrier]
    engine.emit({ kind: 'backgroundTaskChanged', sessionId: session.id, task: carrier })
    engine.changeTurn({ ...engine.latestTurn(session.id)!, status: 'completed', settledAtMs: Date.now() })
    await settle()
  })
  const turnElement = ui.container.querySelector(`[data-turn-id="${turn.id}"]`)!
  const line = turnElement.querySelector('[data-slot="child-work-row"][data-child-id="pong"]')
  assert.ok(line, 'the child that outlived its Turn shows as its line')
  assert.equal(line.closest('[data-slot="turn-work"]'), null, 'below the folded work')
  assert.equal(ui.container.querySelector('[data-background-task-id]'), null, 'its carrier is no background task')
  assert.ok(
    ui.container.querySelector('button[aria-label="Session details, 1 subagent running"]'),
    'a subagent running after its Turn lights the popover trigger'
  )
})

test("a child's progress renders its own line, not settled Turns or the closed popover", async (t) => {
  // Gemini round 3, 1.5: progress ticks while a child outlives its Turn.
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['ticks'] })
  const session = engine.addSession('ticks', {
    turns: 3,
    status: 'working',
    summary: { workspace: '/projects/ticks', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const running = historyItem(session.id, turn.id, 'bg', 1, {
    kind: 'subagent',
    completed: false,
    subagent: subagent({ title: 'Explore', state: 'running', background: true })
  })
  engine.items.set(turn.id, [running])
  const carrier: BackgroundTask = {
    id: 'carrier',
    turnId: turn.id,
    itemId: 'bg',
    kind: 'agent',
    label: 'Explore',
    startedAtMs: Date.now() - 1000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: true
  }
  engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId === session.id ? [carrier] : []
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  // Recording from an earlier commit tells a fiber that rendered from one React kept as it was.
  const renders = recordRenders(t)
  await ui.act(async () => {
    engine.changeTurn({ ...engine.latestTurn(session.id)!, status: 'completed', settledAtMs: Date.now() })
    await settle()
  })
  const settledTurns = [`${session.id}-t1`, `${session.id}-t2`]
  for (const id of settledTurns) assert.ok(ui.container.querySelector(`[data-turn-id="${id}"]`), `${id} shows`)
  renders.length = 0
  for (const progress of ['Reading a.rs', 'Reading b.rs']) {
    await ui.act(async () => {
      const item = { ...running, subagent: { ...running.subagent!, lastMessage: progress } }
      engine.items.set(turn.id, [item])
      engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
      await settle()
    })
  }
  const line = ui.container.querySelector('[data-slot="child-work-row"][data-child-id="bg"]')!
  assert.doesNotMatch(line.textContent!, /Subagent/, 'a standalone row needs no generic label')
  assert.match(line.textContent!, /Reading b\.rs/, "the child's line shows its progress")
  const named = (name: string) => renders.filter((entry) => entry.name === name)
  assert.deepEqual(
    named('KeptSubagents').filter((entry) => settledTurns.includes(entry.props?.turnId as string)),
    [],
    'a settled Turn without running children renders nothing for it'
  )
  assert.deepEqual(named('SessionInspector'), [], 'nor does the closed Session popover')
})

test('the newest child stays reachable at the list limit and another child cannot redraw its detail', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('busy', {
    turns: 2,
    status: 'working',
    summary: { workspace: '/projects/busy', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const earlier = `${session.id}-t1`
  // This child is older than the most recent 500, and sends no event on selection.
  const initial = Array.from({ length: 520 }, (_, index) =>
    historyItem(session.id, earlier, `old-${index}`, index + 1, {
      kind: 'subagent',
      subagent: subagent({ title: `Child ${index}`, state: 'completed', endedAtMs: Date.now() })
    })
  )
  const active = initial[0]!
  active.completed = false
  active.subagent = subagent({ title: 'Still running', state: 'running', background: true })
  engine.items.set(earlier, initial)
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  for (let round = 0; round < 6; round++) await ui.act(() => settle())
  const reads = () => engine.calls.filter(({ name }) => name === 'read_session_subagents').length
  assert.equal(reads(), 5)
  assert.match(
    ui.container.querySelector('[data-slot="subagent-notch"]')?.getAttribute('aria-label') ?? '',
    /Still running: running/,
    'a cold selection shows running children before their next notification'
  )
  const launch = (id: string, position: number) =>
    historyItem(session.id, turn.id, id, position, {
      kind: 'subagent',
      completed: false,
      subagent: subagent({ title: id, state: 'running', background: true })
    })
  const first = launch('Review', 521)
  const second = launch('Research', 522)
  await ui.act(async () => {
    engine.items.set(turn.id, [first, second])
    for (const item of [first, second]) engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
    engine.changeTurn({ ...turn, status: 'completed', settledAtMs: Date.now() })
    await settle()
  })
  const group = [...ui.container.querySelectorAll<HTMLElement>('[data-slot="child-work-group"]')].at(-1)!
  assert.match(group.textContent!, /2 subagents/, 'new children that outlive their Turn stay below the folded work')
  const row = ui.container.querySelector<HTMLElement>('[data-slot="child-work-row"][data-child-id="Review"] button')
  assert.ok(row, 'with a line each')
  const renders = recordRenders(t)
  await ui.act(async () => {
    row.click()
    await settle()
  })
  const detail = () => ui.container.querySelector('[data-slot="child-work-panel"][data-child-id="Review"]')
  assert.ok(detail(), 'opens the right child')
  renders.length = 0
  for (const progress of ['Reading', 'Writing']) {
    await ui.act(async () => {
      const item = { ...second, subagent: { ...second.subagent!, progress } }
      engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
      await settle()
    })
  }
  assert.ok(detail())
  assert.equal(
    renders.filter(({ name }) => name === 'ChildWorkPanel').length,
    0,
    'unrelated progress leaves the detail alone'
  )
  assert.ok(reads() <= 6, 'the full list does not trigger a new walk')
  await ui.act(async () => {
    ui.container.querySelector<HTMLElement>('button[aria-label^="Session details"]')!.click()
    await settle()
  })
  const counts = ui.document.querySelector('button[aria-label^="Open Subagents"]')!
  assert.equal(
    counts.getAttribute('aria-label'),
    'Open Subagents, 3 active · 497 done',
    'earlier live work stays reachable'
  )
})

test('the Session list reads its older children page by page up to its cap', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('many', { summary: { workspace: '/projects/many', provider: 'Claude' } })
  const turn = engine.latestTurn(session.id)!
  engine.items.set(
    turn.id,
    Array.from({ length: 250 }, (_, index) =>
      historyItem(session.id, turn.id, `child-${index}`, index + 1, {
        kind: 'subagent',
        subagent: subagent({ title: `Child ${index}`, state: 'completed', endedAtMs: Date.now() })
      })
    )
  )
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  for (let round = 0; round < 5; round++) await ui.act(() => settle())
  const reads = engine.calls.filter(({ name }) => name === 'read_session_subagents')
  await ui.act(async () => {
    ui.container.querySelector<HTMLElement>('button[aria-label^="Session details"]')!.click()
    await settle()
  })
  const counts = ui.document.querySelector('button[aria-label^="Open Subagents"]')!
  assert.equal(counts.getAttribute('aria-label'), 'Open Subagents, 250 done', 'every page was read')
  assert.equal(reads.length, 3, 'one read per page, none repeated')
})

test('a child detail can load while the Session list fails, and a late detail cannot replace its successor', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPane } = await import('../src/screens/subagents-pane')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('children', { summary: { workspace: '/projects/children', provider: 'Claude' } })
  const turn = engine.latestTurn(session.id)!
  engine.items.set(
    turn.id,
    ['First', 'Second'].map((title, index) =>
      historyItem(session.id, turn.id, title, index + 1, {
        kind: 'subagent',
        subagent: subagent({ title, state: 'completed', endedAtMs: Date.now() })
      })
    )
  )
  const app = await openRealController(engine)
  t.after(() => app.close())
  await app.controller.select(session.id)
  await settle()
  const history = app.controller.selectedSession.read().timeline!
  const exact =
    (id: string) =>
    ({ name, args }: EngineCall) =>
      name === 'read_session_subagents' && !args.list && args.window?.kind === 'around' && args.window.anchorId === id
  const stopListFailure = engine.fail(
    ({ name, args }) => name === 'read_session_subagents' && args.list === true,
    new Error('List transport unavailable')
  )
  const first = engine.hold(exact('First'))
  t.after(() => first.release())
  let backClicks = 0
  const show = async (selectedId?: string) => {
    await ui.render(
      <SubagentsPane
        history={history}
        provider="Claude"
        waiting={new Map()}
        selectedId={selectedId}
        onSelect={() => {}}
        onBack={() => backClicks++}
      />
    )
    await ui.act(() => settle())
  }
  const back = () => ui.container.querySelector<HTMLButtonElement>('button[aria-label="Back to subagents"]')
  const detail = () => ui.container.querySelector('[data-slot="child-work-panel"] h3')?.textContent

  await show('First')
  assert.equal(engine.calls.filter(exact('First')).length, 1, 'the detail starts despite the list failure')
  assert.match(ui.container.textContent!, /Loading content/)
  assert.ok(back(), 'a pending detail still offers Back')
  assert.doesNotMatch(ui.container.textContent!, /List transport unavailable/)

  await show('Second')
  assert.equal(detail(), 'Second', 'the new selection reads its own detail while the first is pending')
  await ui.act(async () => {
    first.release()
    await settle()
  })
  assert.equal(detail(), 'Second', 'the late response cannot replace the selected child')

  await ui.act(async () => {
    const control = back()!
    control.focus()
    control.click()
  })
  assert.equal(backClicks, 1)
  await show()
  assert.match(ui.container.textContent!, /List transport unavailable/)
  const retry = ui.container.querySelector<HTMLButtonElement>('[data-slot="history-content"] button')
  assert.ok(retry)
  assert.ok(ui.document.activeElement === retry, 'Back focuses Retry when the empty list failed')
  stopListFailure()
  await ui.act(async () => {
    retry.click()
    await settle()
  })
  assert.equal(ui.document.activeElement?.getAttribute('data-child-id'), 'First', 'Retry returns focus to the list')
  assert.ok(ui.container.querySelector('[data-slot="subagents-panel"] [data-child-id="Second"]'))
  await show('Second')
  assert.equal(detail(), 'Second')
  assert.equal(engine.calls.filter(exact('Second')).length, 1, 'a resident child needs no separate read')
})

test('a short provider name can recover a task title without exposing the rest of the brief', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPanel } = await import('../src/components/session-timeline/child-work-panel')
  const { childWorkView } = await import('../src/screens/child-work-mapping')
  const { historyItem } = (await import(harnessUrl)) as Harness
  const tasks = [
    { title: 'Claude', brief: 'Claude kota analizi. İncelemeyi yalnızca yerel kayıtlarda yap.' },
    { title: 'Claude', brief: 'Görev: Claude kullanım geçmişi\nAyrıntılı talimatlar burada.' },
    { title: 'Claude', brief: 'Read /tmp/private.txt before starting.' },
    { title: 'Claude', brief: 'Görev: Claude kullanım geçmişi', origin: 'delegated' as const },
    { title: 'Claude SDK', brief: 'Görev: Kurulum kontrolü' }
  ]
  const entries = tasks.map((task, index) => {
    const item = historyItem('session', 'turn', String(index), index, {
      kind: 'subagent',
      subagent: subagent({ ...task, state: 'completed', model: 'GPT-6 Sol' })
    })
    return { child: childWorkView(item, { providerName: 'Codex' })! }
  })
  await ui.render(<SubagentsPanel entries={entries} onSelect={() => {}} onBack={() => {}} />)
  const rows = [...ui.container.querySelectorAll('button[data-child-id]')].map((row) => row.textContent!)
  assert.match(rows[0]!, /Claude kota analizi/)
  assert.match(rows[0]!, /GPT-6 Sol/)
  assert.match(rows[1]!, /Claude kullanım geçmişi/)
  assert.doesNotMatch(rows.join(' '), /İncelemeyi|Ayrıntılı|private|Kurulum/)
  assert.doesNotMatch(rows[3]!, /kullanım geçmişi/, 'an explicitly delegated title stays intact')
  assert.match(rows[4]!, /Claude SDK/)
})

test('retrying a later subagent page keeps focus in the populated list', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPanel } = await import('../src/components/session-timeline/child-work-panel')
  const { HistoryContent } = await import('../src/components/session-timeline/history-content')
  function Pane() {
    const [failed, setFailed] = React.useState(true)
    return (
      <SubagentsPanel
        entries={[{ child: { id: 'visible', title: 'Visible', state: 'running' } }]}
        onSelect={() => {}}
        onBack={() => {}}
        feedback={
          failed ? (
            <HistoryContent view={{ pending: false, error: 'Page unavailable' }} onRetry={() => setFailed(false)} />
          ) : undefined
        }
      />
    )
  }
  await ui.render(<Pane />)
  const retry = ui.container.querySelector<HTMLButtonElement>('[data-slot="history-content"] button')!
  await ui.act(async () => {
    retry.focus()
    retry.click()
  })
  assert.equal(ui.document.activeElement?.getAttribute('data-child-id'), 'visible')
})

test('Back focuses the first visible row when the child opened from the list was evicted', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPanel } = await import('../src/components/session-timeline/child-work-panel')
  const show = (titles: string[]) => ui.render(<Pane titles={titles} />)
  function Pane({ titles }: { titles: string[] }) {
    const [selectedId, setSelectedId] = React.useState<string>()
    return (
      <SubagentsPanel
        entries={titles.map((title) => ({ child: { id: title, title, state: 'completed' } }))}
        selectedId={selectedId}
        onSelect={setSelectedId}
        onBack={() => setSelectedId(undefined)}
      />
    )
  }
  await show(['First', 'Second'])
  const first = ui.container.querySelector<HTMLButtonElement>('[data-child-id="First"]')!
  await ui.act(async () => {
    first.focus()
    first.click()
  })
  await ui.act(async () => {
    const activity = [...ui.container.querySelectorAll('button')].find(
      (button) => button.textContent === 'View activity'
    )!
    activity.click()
  })
  const back = ui.container.querySelector<HTMLButtonElement>('button[aria-label="Back to subagents"]')!
  assert.ok(ui.document.activeElement === back)
  await show(['Second', 'Third'])
  assert.ok(ui.document.activeElement === back, 'an unrelated launch leaves focus on Back')
  await ui.act(async () => back.click())
  assert.equal(ui.document.activeElement?.getAttribute('data-child-id'), 'Second')
})

test('an older child outside the resident list can retry and keeps its detail through later launches', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPane } = await import('../src/screens/subagents-pane')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('older', { summary: { workspace: '/projects/older', provider: 'Claude' } })
  const turn = engine.latestTurn(session.id)!
  const child = (position: number) =>
    historyItem(session.id, turn.id, `child-${position}`, position, {
      kind: 'subagent',
      subagent: subagent({ title: `Child ${position}`, state: 'completed', endedAtMs: Date.now() })
    })
  engine.items.set(
    turn.id,
    Array.from({ length: 501 }, (_, index) => child(index + 1))
  )
  const app = await openRealController(engine)
  t.after(() => app.close())
  await app.controller.select(session.id)
  await settle()
  const history = app.controller.selectedSession.read().timeline!
  const stopFailure = engine.fail(
    ({ name, args }) => name === 'read_session_subagents' && args.window?.kind === 'around',
    new Error('Detail transport unavailable')
  )
  await ui.render(
    <SubagentsPane
      history={history}
      provider="Claude"
      waiting={new Map()}
      selectedId="child-1"
      onSelect={() => {}}
      onBack={() => {}}
    />
  )
  for (let round = 0; round < 7; round++) await ui.act(() => settle())
  const detail = () => ui.container.querySelector('[data-slot="child-work-panel"][data-child-id="child-1"]')
  assert.match(ui.container.textContent!, /Detail transport unavailable/)
  const back = ui.container.querySelector<HTMLButtonElement>('button[aria-label="Back to subagents"]')
  assert.ok(back, 'a detail read failure still offers Back')
  const retry = ui.container.querySelector<HTMLButtonElement>('[data-slot="history-content"] button')!
  await ui.act(async () => retry.focus())
  assert.ok(ui.document.activeElement === retry)
  stopFailure()
  const gate = engine.hold(({ name, args }) => name === 'read_session_subagents' && args.window?.kind === 'around')
  await ui.act(async () => {
    retry.click()
    await settle()
  })
  assert.match(ui.container.textContent!, /Loading content/)
  assert.ok(ui.document.activeElement === back, 'keyboard Retry returns focus to Back while loading')
  await ui.act(async () => {
    gate.release()
    await settle()
  })
  assert.ok(detail(), 'the clicked child is outside the newest 500')
  assert.ok(ui.document.activeElement === back, 'the loaded detail keeps the same Back control')
  await ui.act(async () => {
    engine.emit({ kind: 'itemChanged', sessionId: session.id, item: child(502) })
    await settle()
  })
  assert.ok(detail(), 'a new launch keeps the open detail')
  assert.equal(history.subagents().entries().length, 500)
  assert.ok(history.subagents().entry('child-3'), 'inspecting an old child never displaces a resident one')
  assert.equal(history.subagents().entry('child-1'), undefined)
  assert.equal(engine.calls.filter(({ name }) => name === 'read_session_subagents').length, 7)
  const reopened = child(2)
  reopened.subagent = subagent({ title: 'Reopened', state: 'running' })
  reopened.completed = false
  await ui.act(async () => {
    engine.emit({ kind: 'itemChanged', sessionId: session.id, item: reopened })
    await settle()
  })
  assert.equal(history.subagents().entry(reopened.id)?.subagent?.state, 'running')
  assert.ok(detail(), 'even reactivating another older child keeps this detail open')
})

for (const [transition, total, ending] of [
  ['a loaded child finishes', 501, 501],
  ['a child in the pending response finishes', 501, 401],
  ['a new child first appears settled', 500, 501]
] as const) {
  test(`the initial list keeps walking when ${transition} during an earlier read`, async (t) => {
    const ui = await renderApp(t)
    const { useSubagentList } = await import('../src/screens/use-session-subagents')
    const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
    const engine = new ScriptedEngine({})
    const session = engine.addSession('walk', { summary: { workspace: '/projects/walk', provider: 'Claude' } })
    const turn = engine.latestTurn(session.id)!
    const children = Array.from({ length: total }, (_, index) =>
      historyItem(session.id, turn.id, `child-${index + 1}`, index + 1, {
        kind: 'subagent',
        completed: false,
        subagent: subagent({ title: 'Working', state: 'running', background: true })
      })
    )
    engine.items.set(turn.id, children)
    const app = await openRealController(engine)
    t.after(() => app.close())
    await app.controller.select(session.id)
    await settle()
    const history = app.controller.selectedSession.read().timeline!
    const gate = engine.hold(({ name, args }) => name === 'read_session_subagents' && args.window?.kind === 'before')
    function List() {
      const { reading } = useSubagentList(history)
      return <div>{reading ? 'Loading' : 'Ready'}</div>
    }
    await ui.render(<List />)
    await ui.act(() => settle())
    const page = history.subagents()
    assert.equal(page.entries().length, 100)
    const ended = historyItem(session.id, turn.id, `child-${ending}`, ending, {
      kind: 'subagent',
      completed: true,
      subagent: subagent({ title: 'Done', state: 'completed', endedAtMs: Date.now() })
    })
    await ui.act(async () => {
      children[ending - 1] = ended
      engine.emit({ kind: 'itemChanged', sessionId: session.id, item: ended })
      await settle()
      gate.release()
    })
    for (let round = 0; round < 7; round++) await ui.act(() => settle())
    assert.equal(page.entries().length, 500)
    assert.equal(page.entries()[0]?.id, 'child-1')
    assert.equal(page.entry(ended.id), undefined, 'all 500 places belong to active children')
    assert.equal(ui.container.textContent, 'Ready')
    assert.ok(engine.calls.filter(({ name }) => name === 'read_session_subagents').length <= 6)
  })
}

test('the Session list reads newer children up to its cap too', async (t) => {
  // Gemini round 3, 4: a list whose newest page always says there is a newer one stops at the cap.
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('growing', { summary: { workspace: '/projects/growing', provider: 'Claude' } })
  const turn = engine.latestTurn(session.id)!
  let pages = 0
  engine.handlers.set('read_session_subagents', ({ sessionId }) => {
    const start = pages++ * 100
    const entries = Array.from({ length: 100 }, (_, index) =>
      historyItem(sessionId!, turn.id, `child-${start + index}`, start + index + 1, {
        kind: 'subagent',
        subagent: subagent({ title: `Child ${start + index}`, state: 'completed', endedAtMs: Date.now() })
      })
    )
    return {
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      sessionId: sessionId!,
      parentId: sessionId!,
      collectionRevision: null,
      entries,
      beforeCursor: String(start + 1),
      afterCursor: String(start + 100),
      hasOlder: false,
      hasNewer: true
    }
  })
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  for (let round = 0; round < 10; round++) await ui.act(() => settle())
  assert.equal(pages, 5, 'reads stop once 500 children are resident')
})

test('a queue held by running subagents names them as subagents', async () => {
  // Gemini round 3, 1.6: a subagent's carrier holds the queue, and is no background task.
  const { backgroundTasksHoldReason } = await import('../src/components/composer/queue-wording')
  const child = (label: string) => ({ label, subagent: true })
  assert.equal(
    backgroundTasksHoldReason([child('Ping'), child('Pong')]),
    '2 subagents are still running. This sends when they end.'
  )
  assert.equal(
    backgroundTasksHoldReason([{ label: 'npm run dev', subagent: false }, child('Ping')]),
    '1 background task and 1 subagent are still running. This sends when they end.'
  )
})

test("a child's question names the child on its card and its line", async () => {
  const { awaitingQuestionTitle, questionCardQuestions } = await import('../src/screens/request-mapping')
  const question = {
    id: 'q',
    sessionId: 'session',
    turnId: 'turn',
    questions: [
      {
        id: 'one',
        prompt: 'Include test helpers?',
        options: [],
        multiSelect: false,
        allowFreeText: true,
        optional: false
      }
    ],
    answers: [],
    status: 'pending',
    submitting: false,
    uncertain: false,
    canCancel: false,
    childTitle: 'Explore'
  } satisfies QuestionRequest
  assert.equal(questionCardQuestions(question)[0]!.prompt, 'Explore: Include test helpers?')
  assert.equal(awaitingQuestionTitle(question, 'Question'), 'Explore: Include test helpers?')
  const parent = { ...question, childTitle: undefined }
  assert.equal(questionCardQuestions(parent)[0]!.prompt, 'Include test helpers?')
  assert.equal(awaitingQuestionTitle(parent, 'Question'), 'Include test helpers?')
})

test('an agent task the provider never linked to its child is still no background task', async (t) => {
  // Gemini round 2, 3.9: Claude can report a background child's task before, or without,
  // naming its launch; the app shows the child, never the task.
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['unlinked'] })
  const session = engine.addSession('unlinked', {
    status: 'working',
    summary: { workspace: '/projects/unlinked', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const pong = historyItem(session.id, turn.id, 'pong', 1, {
    kind: 'subagent',
    completed: false,
    subagent: subagent({ title: 'Pong', state: 'running', background: true })
  })
  engine.items.set(turn.id, [pong])
  const task = (id: string, state: BackgroundTask['state']): BackgroundTask => ({
    id,
    turnId: turn.id,
    itemId: null,
    kind: 'agent',
    label: 'Pong',
    startedAtMs: Date.now() - 1000,
    state,
    outputRevision: id,
    outputWhileRunning: true
  })
  // An earlier child's carrier that ended unlinked ends on no line of its own either.
  const tasks = [
    task('carrier', { kind: 'running' }),
    task('ended-carrier', { kind: 'ended', reason: 'exited', exitCode: 0, atMs: Date.now() })
  ]
  engine.handlers.set('read_background_tasks', ({ sessionId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId === session.id ? tasks : []
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  await ui.act(async () => {
    engine.changeTurn({ ...engine.latestTurn(session.id)!, status: 'completed', settledAtMs: Date.now() })
    await settle()
  })
  assert.ok(ui.container.querySelector('[data-slot="child-work-row"][data-child-id="pong"]'), 'the child shows')
  // Shown elements are compared by their text: a failing comparison of a DOM node would print
  // the whole window.
  const shown = (selector: string) => ui.container.querySelector(selector)?.outerHTML ?? null
  assert.equal(shown('[data-slot="background-task-row"]'), null, 'its task is no row')
  assert.equal(shown('button[aria-label*="background task"]'), null, 'the popover trigger counts no background task')
  assert.equal(shown('[data-slot="background-task-end-line"]'), null, 'nor an end line')
  await ui.act(async () => {
    ui.container.querySelector<HTMLElement>('button[aria-label^="Session details"]')!.click()
    await settle()
  })
  const inspector = ui.document.querySelector('[role="dialog"][aria-label="Session details"]')!
  assert.ok(inspector, 'the popover opens')
  assert.doesNotMatch(inspector.textContent!, /Background tasks|ended/, 'and lists neither carrier as a task')
})

test("a Turn's running children and unfinished tasks stay as the reader left them once it settles", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const launch = (sessionId: string, turnId: string) =>
    ['one', 'two', 'three'].map((name, index) =>
      historyItem(sessionId, turnId, `${sessionId}-${name}`, index + 1, {
        kind: 'subagent',
        completed: false,
        subagent: subagent({ title: name, state: 'running', background: true })
      })
    )
  const other = engine.addSession('other', { summary: { workspace: '/projects/audit', provider: 'Claude' } })
  engine.items.set(engine.latestTurn(other.id)!.id, launch(other.id, engine.latestTurn(other.id)!.id))
  const session = engine.addSession('audit', {
    status: 'working',
    summary: { workspace: '/projects/audit', provider: 'Claude' }
  })
  const progress = {
    tasks: {
      explanation: null,
      steps: [
        { id: 'a', text: 'Merge the branch', status: 'completed' as const },
        { id: 'b', text: 'Audit with agents', status: 'inProgress' as const },
        { id: 'c', text: 'Fix the findings', status: 'pending' as const }
      ]
    },
    usage: null,
    context: null
  }
  const turn = { ...engine.latestTurn(session.id)!, progress }
  const children = launch(session.id, turn.id)
  const reply = historyItem(session.id, turn.id, 'reply', 4, {
    kind: 'assistantMessage',
    text: textValue('reply-text', 'The agents are running.')
  })
  engine.items.set(turn.id, [...children, reply])
  engine.changeTurn(turn)
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  const act = (change: () => void | Promise<void>) =>
    ui.act(async () => {
      await change()
      for (let step = 0; step < 4; step++) await settle()
    })
  const select = (id: string) => act(() => app.controller.select(id))
  const find = (selector: string) => ui.container.querySelector<HTMLElement>(selector)
  const groupToggle = () => find('[data-slot="child-work-group"] button')!
  const open = (toggle: HTMLElement) => toggle.getAttribute('aria-expanded')

  await select(session.id)
  assert.equal(open(groupToggle()), 'true', 'children at work show until the reader folds them')
  await act(() => groupToggle().click())
  await select(other.id)
  assert.match(find('[data-slot="child-work-group"]')!.textContent!, /3 subagents.*3 running/)
  assert.equal(open(groupToggle()), 'true', 'a few children that outlived their Turn keep their lines in sight')
  await select(session.id)
  assert.equal(open(groupToggle()), 'false', 'a folded group stays folded after another Session')

  await act(() =>
    engine.changeTurn({
      ...turn,
      status: 'completed',
      settledAtMs: Date.now(),
      finalAssistantMessage: reply
    })
  )
  assert.equal(ui.container.querySelectorAll('[data-slot="child-work-group"]').length, 1)
  assert.equal(groupToggle().closest('[data-slot="turn-work"]'), null, 'in place of the folded work')
  assert.equal(open(groupToggle()), 'false', 'and as the reader left it')
  const tasks = () => find('[data-slot="task-list"]')!
  const answer = [...ui.container.querySelectorAll('p')].find((p) => /agents are running/.test(p.textContent!))!
  assert.ok(answer.compareDocumentPosition(tasks()) & 4, 'the unfinished tasks follow the reply')
  assert.equal(tasks().closest('[data-slot="turn-work"]'), null)
  assert.ok(tasks().querySelector('[aria-label="In progress"]'), 'their step is at work while the agents are')
  await act(() => tasks().querySelector('button')!.click())
  assert.match(tasks().textContent!, /Tasks 1\/3Audit with agents$/, 'folded, the list names the current step')

  await select(other.id)
  assert.equal(open(groupToggle()), 'true', 'another Session keeps its own')
  await select(session.id)
  assert.equal(open(tasks().querySelector('button')!), 'false', 'the folded list stays folded')
  await act(() => tasks().querySelector('button')!.click())
  await act(() => {
    const ended = children.map((item) => ({
      ...item,
      completed: true,
      subagent: { ...item.subagent!, state: 'completed' as const, endedAtMs: Date.now() }
    }))
    engine.items.set(turn.id, [...ended, reply])
    for (const item of ended) engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
  })
  assert.match(
    find('[data-slot="child-work-group"]')!.textContent!,
    /3 subagents/,
    'their lines stay where they were once they ended'
  )
  assert.ok(tasks().querySelector('[aria-label="Completion not reported"]'), 'no agent works on the step any more')
})

test('the work folds while the agent only waits for its subagents, and the Turn ends as one', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('waits', {
    status: 'working',
    summary: { workspace: '/projects/waits', provider: 'Codex' }
  })
  const turn = { ...engine.latestTurn(session.id)!, startedAtMs: Date.now() - 200_000 }
  const at = (id: string, position: number, patch: Partial<HistoryItem>) =>
    historyItem(session.id, turn.id, id, position, patch)
  const call = (id: string, position: number, title: string, status: 'running' | 'succeeded') =>
    at(id, position, {
      kind: 'tool',
      completed: status !== 'running',
      work: {
        title: textValue(`${id}-title`, title),
        status,
        output: textValue(`${id}-output`, ''),
        outputDroppedBytes: 0,
        changeCount: 0
      }
    })
  const child = (id: string, position: number, state: Subagent['state'] = 'running') =>
    at(id, position, {
      kind: 'subagent',
      completed: state !== 'running',
      subagent: subagent({ title: id, state, ...(state === 'running' ? {} : { endedAtMs: Date.now() }) })
    })
  const said = at('said', 1, { text: textValue('said-text', 'Each crate gets its own agent.') })
  const wait = (position: number, status: 'running' | 'succeeded') =>
    call(`wait-${position}`, position, 'bytebite-code.task_wait', status)
  const items = new Map<string, HistoryItem>()
  const put = (...next: HistoryItem[]) => {
    for (const item of next) items.set(item.id, item)
    engine.items.set(
      turn.id,
      [...items.values()].sort((a, b) => a.position - b.position)
    )
  }
  put(said, child('Queue', 2), child('Engine', 3), call('docs', 4, 'Update the docs', 'succeeded'))
  put(child('Provider', 5), child('Runtime', 6), wait(7, 'running'))
  engine.changeTurn(turn)
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  const act = (change: () => unknown) =>
    ui.act(async () => {
      await change()
      for (let step = 0; step < 4; step++) await settle()
    })
  await act(() => app.controller.select(session.id))
  const view = () => ui.container.querySelector<HTMLElement>(`[data-turn-id="${turn.id}"]`)!
  const lines = () => [...view().querySelectorAll('[data-slot="turn-line"]')].map((line) => line.textContent!)
  const launched = () =>
    [...view().querySelectorAll('[data-slot="child-work-row"]')].map((row) => row.getAttribute('data-child-id'))
  const four = ['Queue', 'Engine', 'Provider', 'Runtime']
  const change = (...next: HistoryItem[]) => {
    put(...next)
    for (const item of next) engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
  }
  const waits = (subagentWait?: SessionSummary['subagentWait']) =>
    engine.emit({ kind: 'sessionChanged', session: { ...session, subagentWait } })

  assert.match(view().textContent!, /Used 1 tool/, 'work in progress is open')
  assert.doesNotMatch(view().textContent!, /task_wait/, 'a wait is no work')
  assert.deepEqual(launched(), four)

  const startedAtMs = turn.startedAtMs + 128_000
  await act(() => waits({ turnId: turn.id, startedAtMs, position: 7 }))
  assert.deepEqual(lines(), ['Worked for 2m 8s · waiting for subagents'])
  assert.doesNotMatch(view().textContent!, /Used 1 tool/, 'the work so far folds')
  assert.match(view().textContent!, /Each crate gets its own agent\./, 'the last words stay')
  assert.deepEqual(launched(), four, 'and every line, in two groups that stay open')
  assert.ok(ui.container.querySelector('button[aria-label="Stop the agent"]'), 'the Turn is still open')

  await act(() => {
    change(wait(7, 'succeeded'), child('Queue', 2, 'completed'), call('fix', 8, 'Fix the restart case', 'running'))
    waits({ turnId: turn.id, startedAtMs, position: 7, resumedAtMs: Date.now() })
  })
  assert.equal(lines()[0], 'Worked for 2m 8s')
  assert.match(lines()[1]!, /^Working for/, 'the work since the wait has its own line')
  assert.match(view().textContent!, /Fix the restart case/)
  assert.doesNotMatch(view().textContent!, /Used 1 tool/)
  await act(() => view().querySelector<HTMLElement>('[data-slot="turn-line"]')!.click())
  assert.match(view().textContent!, /Used 1 tool.*Working for.*Fix the restart case/, 'opened, the work is in order')
  assert.deepEqual(launched(), four, 'with each line once')
  await act(() => view().querySelector<HTMLElement>('[data-slot="turn-line"]')!.click())

  const answer = at('answer', 9, { text: textValue('answer-text', 'All four are done.') })
  await act(() => {
    change(call('fix', 8, 'Fix the restart case', 'succeeded'), answer)
    engine.changeTurn({
      ...turn,
      status: 'completed',
      settledAtMs: turn.startedAtMs + 190_000,
      finalAssistantMessage: answer
    })
    waits()
  })
  assert.equal(lines().length, 1, 'the ended Turn is one Turn')
  assert.match(lines()[0]!, /^Worked for 3m 10s/)
  assert.doesNotMatch(view().textContent!, /Used \d tools?|Each crate gets/)
  assert.deepEqual(launched(), four, 'its subagents stand where they did')
})

test("the composer's notch follows subagents at work and keeps an end until the user has seen it", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('notch', {
    status: 'working',
    summary: { workspace: '/projects/notch', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const child = (id: string, position: number, patch: Partial<Subagent> & Pick<Subagent, 'state'>) =>
    historyItem(session.id, turn.id, id, position, {
      kind: 'subagent',
      completed: patch.state !== 'running',
      subagent: subagent({ title: id, ...patch })
    })
  const ended = { endedAtMs: Date.now() }
  const items = [
    child('Earlier', 1, { state: 'completed', ...ended }),
    child('Review', 2, { state: 'running', progress: 'Reading queue.rs', lastMessage: 'Starting.' }),
    child('Research', 3, { state: 'running' })
  ]
  engine.items.set(turn.id, items)
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  const act = (change: () => unknown) =>
    ui.act(async () => {
      await change()
      for (let step = 0; step < 4; step++) await settle()
    })
  await act(() => app.controller.select(session.id))
  const notch = () => ui.container.querySelector<HTMLElement>('[data-slot="subagent-notch"]')
  const label = () => notch()?.getAttribute('aria-label')
  const badge = () => notch()?.querySelector('[data-slot="child-work-mark"]')?.getAttribute('data-state')
  const settleChild = (index: number, state: Subagent['state']) =>
    act(() => {
      const item = { ...items[index]!, completed: true, subagent: { ...items[index]!.subagent!, state, ...ended } }
      items[index] = item
      engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
    })
  assert.equal(label(), 'Subagents. Review: running, Research: running', 'one that ended before is no news')
  const line = (id: string) => ui.container.querySelector(`[data-slot="child-work-row"][data-child-id="${id}"]`)!
  assert.match(line('Review').textContent!, /Reading queue\.rs$/, 'a line at work says what it does now')
  assert.match(line('Research').textContent!, /running$/, 'or that it runs while it reported nothing')

  await settleChild(1, 'stopped')
  assert.equal(label(), 'Subagents. Review: stopped, Research: running')
  assert.equal(badge(), 'running')
  assert.match(line('Review').textContent!, /stopped/, 'a stopped child never reads as done')
  await settleChild(2, 'completed')
  assert.equal(label(), 'Subagents. Review: stopped, Research: done', 'the last end stays in sight')
  assert.equal(badge(), 'neutral')

  await act(() => notch()!.click())
  assert.ok(ui.container.querySelector('[data-slot="subagents-panel"]'), 'it opens the Subagents tab')
  assert.equal(notch(), null, 'where the ends are seen')
})

test("a new message clears the notch's ended subagents, and a failed read says so", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const session = engine.addSession('sent', {
    status: 'working',
    summary: { workspace: '/projects/sent', provider: 'Claude' }
  })
  const turn = engine.latestTurn(session.id)!
  const running = historyItem(session.id, turn.id, 'Review', 1, {
    kind: 'subagent',
    completed: false,
    subagent: subagent({ title: 'Review', state: 'running' })
  })
  engine.items.set(turn.id, [running])
  const allow = engine.fail(
    ({ name, args }) => name === 'read_session_subagents' && args.list === true,
    new Error('List transport unavailable')
  )
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  const act = (change: () => unknown) =>
    ui.act(async () => {
      await change()
      for (let step = 0; step < 4; step++) await settle()
    })
  await act(() => app.controller.select(session.id))
  const notch = () => ui.container.querySelector<HTMLElement>('[data-slot="subagent-notch"]')
  const label = () => notch()?.getAttribute('aria-label') ?? ''
  assert.match(label(), /Could not read the subagents/, 'the failure is not silent')
  allow()
  await act(() => notch()!.click())
  assert.match(ui.container.querySelector('[data-slot="subagents-panel"]')!.textContent!, /Review/)
  assert.equal(label(), 'Subagents. Review: running', 'the read in the tab it opens serves the notch too')
  await act(() => ui.container.querySelector<HTMLElement>('button[aria-label="Close side panel"]')!.click())

  await act(() => {
    const item = {
      ...running,
      completed: true,
      subagent: { ...running.subagent!, state: 'completed' as const, endedAtMs: Date.now() }
    }
    engine.items.set(turn.id, [item])
    engine.emit({ kind: 'itemChanged', sessionId: session.id, item })
    engine.changeTurn({ ...turn, status: 'completed', settledAtMs: Date.now() })
  })
  assert.match(label(), /Review: done/)
  const turnNamed = (id: string, origin: TurnOverview['origin'], position: number) => ({
    ...turn,
    id,
    origin,
    position,
    status: 'working' as const
  })
  await act(() => engine.changeTurn(turnNamed('woken', 'provider', turn.position + 1)))
  assert.match(label(), /Review: done/, 'a Turn the child woke is not the user')
  await act(() => engine.changeTurn(turnNamed('next', 'user', turn.position + 2)))
  assert.equal(notch(), null)
})

test('the focused subagent follows its row from Active to Done', async (t) => {
  const ui = await renderApp(t)
  const { SubagentsPanel } = await import('../src/components/session-timeline/child-work-panel')
  const show = (state: 'running' | 'completed') =>
    ui.render(
      <SubagentsPanel
        entries={[{ child: { id: 'child', title: 'Child', state } }]}
        onSelect={() => {}}
        onBack={() => {}}
      />
    )
  await show('running')
  const row = () => ui.container.querySelector<HTMLButtonElement>('button[data-child-id="child"]')!
  row().focus()
  await show('completed')
  assert.equal(ui.document.activeElement, row())
})

test('reading a fork keeps an inherited paragraph in place without reporting source ids', async (t) => {
  const ui = await renderApp(t)
  const { SessionView } = await import('../src/components/session-view/session-view')
  const reports: import('../src/components/session-view/session-view').HistoryViewport[] = []
  const show = () =>
    ui.render(
      <SessionView
        composer={null}
        history={{
          firstVisiblePosition: 0,
          hasOlder: false,
          loading: false,
          onLoad() {},
          onViewport: (view) => reports.push(view)
        }}
        timeline={
          <>
            <div data-turn-id="original" data-session-id="source" data-inherited="true">
              <div data-item-id="reply">
                <div data-slot="chat-markdown">
                  <pre>Diagram</pre>
                  <p>Reading here</p>
                </div>
              </div>
            </div>
            <div data-turn-id="local" data-session-id="fork" />
          </>
        }
      />
    )
  await show()
  const scroll = ui.container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
  Object.defineProperties(scroll, { scrollHeight: { value: 2000 }, clientHeight: { value: 400 } })
  const rect = (top: number, height: number) => new DOMRect(0, top, 600, height)
  scroll.getBoundingClientRect = () => rect(0, 400)
  let growth = 0
  const place = (selector: string, top: number, height: number) => {
    const node = scroll.querySelector<HTMLElement>(selector)!
    node.getBoundingClientRect = () => rect(top + (top ? growth : 0) - scroll.scrollTop, height)
  }
  place('[data-turn-id="original"]', 0, 900)
  place('[data-item-id]', 0, 900)
  place('pre', 0, 500)
  place('p', 500, 400)
  place('[data-turn-id="local"]', 900, 900)
  const move = async (top: number) =>
    ui.act(async () => {
      scroll.scrollTop = top
      scroll.dispatchEvent(new window.Event('scroll'))
    })
  await move(800)
  assert.deepEqual(reports.at(-1)?.visibleIds, ['local'])
  assert.equal(reports.at(-1)?.anchorId, 'local')
  await move(500)
  assert.deepEqual(reports.at(-1)?.visibleIds, [])
  assert.equal(reports.at(-1)?.anchorId, undefined)
  assert.equal(reports.at(-1)?.anchorItemId, undefined)
  growth = 120
  await show()
  assert.equal(scroll.scrollTop, 620)
})

test('a fork opens the source message attachment in its own preview', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const source = engine.addSession('source', { summary: {} })
  const turn = engine.latestTurn(source.id)!
  const attachment = { id: 'file', name: 'draft.txt', kind: 'text' as const, mimeType: 'text/plain', sizeBytes: 5 }
  engine.changeTurn({ ...turn, userMessage: { ...turn.userMessage!, attachments: [attachment] } })
  const fork = engine.addSession('fork', {
    summary: {
      fork: { sourceId: source.id, sourceReference: 'ref', turnId: turn.id, position: turn.position, boundary: null }
    }
  })
  engine.handlers.set('read_message_attachment', ({ sessionId }) => ({
    attachment,
    textPreview: sessionId === source.id ? 'hello' : 'wrong session',
    dataBase64: ''
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(fork.id)
    await settle()
  })
  await ui.act(async () => {
    ui.container.querySelector<HTMLButtonElement>('button[aria-label="Inspect draft.txt"]')!.click()
    await settle()
  })
  assert.equal(ui.document.querySelector('[aria-label="Prepared attachment text"]')?.textContent, 'hello')
})

test('open Session details refreshes when a queued photo steer settles on the same item', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const steer = {
    commandId: 'command',
    itemId: 'notice',
    turnId: 'reader-t1',
    queueMessageId: 'queued',
    text: '',
    reason: null,
    status: 'submitting' as const
  }
  const session = engine.addSession('reader', { status: 'working', summary: { latestSteer: steer } })
  let applied = false
  const photo = { id: 'photo', name: 'photo.png', kind: 'image', mimeType: 'image/png', sizeBytes: 50 }
  engine.handlers.set('session_attachments', () =>
    applied ? { total: 1, entries: [[steer.itemId, photo]] } : { total: 0, entries: [] }
  )
  engine.handlers.set('read_message_attachment', () => ({ attachment: photo, dataBase64: '', textPreview: null }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(session.id)
    await settle()
  })
  await ui.act(async () => {
    ui.container.querySelector<HTMLButtonElement>('button[aria-label^="Session details"]')!.click()
    await settle()
  })
  const inspect = () => ui.document.querySelector('[aria-label="Inspect photo.png"]')
  assert.equal(inspect(), null)
  assert.ok(engine.calls.some((call) => call.name === 'session_attachments'))
  await ui.act(async () => {
    applied = true
    engine.emit({ kind: 'sessionChanged', session: { ...session, latestSteer: { ...steer, status: 'applied' } } })
    await settle()
  })
  assert.ok(inspect())
})
