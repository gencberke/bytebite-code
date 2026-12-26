import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  BackgroundTask,
  Command,
  EngineUpdate,
  HistoryItem,
  HistoryTextValue,
  SessionControl,
  SessionSummary,
  Snapshot,
  TurnOverview,
  WorkspaceChangesSnapshot
} from '../src/generated/contracts'

const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type CallArgs = { sessionId?: string; taskId?: string; countsOnly?: boolean }
type Engine = {
  snapshot: Snapshot
  addSession(
    id: string,
    options: { summary: Partial<SessionSummary>; turns?: number; status?: TurnOverview['status'] }
  ): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  items: Map<string, HistoryItem[]>
  hold(name: string): { release(): void }
  handlers: Map<string, (args: CallArgs) => unknown>
  calls: { name: string; args: CallArgs }[]
  dispatched: Command[]
}
type Harness = {
  ScriptedEngine: new (snapshot: Partial<Snapshot>) => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
  settle(): Promise<void>
  turnOverview(
    id: string,
    turnId: string,
    position: number,
    status: TurnOverview['status'],
    patch: Partial<TurnOverview>
  ): TurnOverview
  historyItem(id: string, turnId: string, itemId: string, position: number, patch: Partial<HistoryItem>): HistoryItem
  textValue(id: string, preview: string): HistoryTextValue
}

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function renderApp(t: TestContext) {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const scrolled: Array<{ id: string; block?: ScrollLogicalPosition }> = []
  window.HTMLElement.prototype.scrollTo = () => {}
  window.HTMLElement.prototype.scrollIntoView = function (options?: ScrollIntoViewOptions) {
    if (this.dataset.backgroundTaskId) scrolled.push({ id: this.dataset.backgroundTaskId, block: options?.block })
  }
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
    document: window.document,
    container,
    scrolled,
    act,
    render: (body: React.ReactNode) => act(async () => root.render(<TooltipProvider>{body}</TooltipProvider>))
  }
}

test('the selected Session shows, opens, stops and follows background tasks through the real sources', async (t) => {
  const ui = await renderApp(t)
  const { sessionRow } = await import('../src/screens/session-list-mapping')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, turnOverview, historyItem, textValue } = (await import(
    harnessUrl
  )) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['server'] })
  const server = engine.addSession('server', {
    status: 'working',
    summary: { workspace: '/projects/server', provider: 'Claude' }
  })
  engine.addSession('folder', { summary: { workspace: '/projects/folder' } })
  const stateFor = (patch: Partial<typeof server>, hasAgent = false) =>
    sessionRow({ ...server, ...patch }, { hasAgent, hasCommand: true }).state
  assert.equal(stateFor({ latestTurnStatus: 'working' }), 'working')
  assert.equal(stateFor({ latestTurnStatus: 'stopping' }), 'working')
  assert.equal(stateFor({ latestTurnStatus: 'failed' }), 'failed')
  assert.equal(stateFor({ latestTurnStatus: 'completed' }, true), 'working')
  assert.equal(stateFor({ latestTurnStatus: 'working', pendingRequests: 1 }), 'needs-approval')
  assert.equal(stateFor({ latestTurnStatus: 'working', pendingRequests: 1, pendingQuestions: 1 }), 'needs-answer')
  assert.equal(stateFor({ latestTurnStatus: 'completed' }, false), 'done')
  const job: BackgroundTask = {
    id: 'job',
    turnId: 'server-t1',
    itemId: 'start',
    kind: 'command',
    label: "/bin/zsh -lc 'npm run dev -- --port 5179'",
    shortLabel: 'npm run dev',
    startedAtMs: Date.now() - 12000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: false
  }
  const owningTurn = engine.latestTurn(server.id)!
  const start = historyItem(server.id, owningTurn.id, job.itemId!, 1, {
    kind: 'commandExecution',
    work: {
      title: textValue('start:title', job.label),
      status: 'running',
      output: textValue('start:output', ''),
      outputDroppedBytes: 0,
      changeCount: 0
    }
  })
  engine.items.set(owningTurn.id, [start])
  engine.changeTurn({ ...owningTurn, itemCount: 2 })
  const ended: BackgroundTask = {
    ...job,
    id: 'older',
    itemId: null,
    label: 'check',
    shortLabel: undefined,
    outputRevision: 'ended',
    state: { kind: 'ended', reason: 'exited', exitCode: 1, atMs: job.startedAtMs + 379000 }
  }
  const queued = {
    ...server,
    queue: {
      entries: [
        {
          id: 'queued',
          text: 'Review after restart',
          modelSelection: server.latestModelSelection,
          runtimeMode: 'Default',
          workModes: null
        }
      ],
      paused: false,
      pauseReason: null
    }
  }
  engine.snapshot.sessions = engine.snapshot.sessions.map((row) => (row.id === server.id ? queued : row))
  engine.handlers.set(
    'read_session_control',
    ({ sessionId }) =>
      ({
        epoch: engine.snapshot.epoch,
        sequence: engine.snapshot.sequence,
        sessionId: sessionId!,
        summary: engine.snapshot.sessions.find((row) => row.id === sessionId)!,
        latestTurn: engine.latestTurn(sessionId!),
        runtimePresent: sessionId === server.id,
        pendingRequests: [],
        ...(sessionId === server.id
          ? {
              waitingForBackgroundTasks: true,
              checkout: { label: 'main', isWorktree: false, detached: false }
            }
          : {})
      }) satisfies SessionControl
  )
  engine.handlers.set('read_background_tasks', ({ sessionId, taskId }) => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId,
    tasks: sessionId !== server.id ? [] : taskId === ended.id ? [ended] : [job]
  }))
  let failJobOutput = true
  engine.handlers.set('read_background_task_output', ({ taskId }) => {
    if (taskId !== job.id) return { tail: 'build failed', revision: 'ended', droppedBytes: '4' }
    if (failJobOutput) throw new Error('Read interrupted')
    return { tail: '', revision: 'running', droppedBytes: '0' }
  })
  engine.handlers.set(
    'read_workspace_changes',
    ({ sessionId }) =>
      ({
        epoch: engine.snapshot.epoch,
        sessionId: sessionId!,
        workspace: server.workspace,
        data: {
          kind: 'ready',
          truncated: false,
          files: [
            {
              path: 'app.ts',
              layer: 'unstaged',
              change: 'modified',
              additions: 12,
              deletions: 2,
              availability: 'ready',
              patch: '',
              message: null
            }
          ]
        }
      }) satisfies WorkspaceChangesSnapshot
  )

  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(server.id)
    await settle()
  })
  const button = (name: string, parent: ParentNode = ui.document) => {
    const match = [...parent.querySelectorAll('button')].find(
      (candidate) => (candidate.getAttribute('aria-label') ?? candidate.textContent?.trim()) === name
    )
    assert.ok(match, name)
    return match
  }
  const click = (target: HTMLButtonElement) =>
    ui.act(async () => {
      target.click()
      await settle()
    })
  const owningTurnElement = ui.container.querySelector('[data-turn-id="server-t1"]')!
  const work = owningTurnElement.querySelector('[data-slot="turn-work"]')!
  const running = work.querySelector('[data-background-task-id="job"]')!
  assert.ok(running, 'the running task row is part of its working Turn')
  assert.equal(work.querySelector('[data-slot="turn-activity-line"]'), null, 'a working Turn has no closing line')
  assert.equal(owningTurnElement.querySelectorAll('[data-background-task-id="job"]').length, 1)
  await ui.act(async () => {
    engine.changeTurn({ ...engine.latestTurn(server.id)!, status: 'completed', settledAtMs: Date.now() })
    engine.emit({ kind: 'sessionChanged', session: { ...queued, latestTurnStatus: 'completed' } })
    await settle()
  })
  const activeRow = ui.container.querySelector('[data-background-task-id="job"]')!
  assert.ok(activeRow, 'the task stays visible below the folded Turn')
  assert.equal(activeRow.closest('[data-slot="turn-work"]'), null)
  assert.match(activeRow.textContent!, /running\s*\d+s/)
  const sidebarRow = ui.container.querySelector('[data-session-row-id="server"]')!
  assert.equal(
    sidebarRow.querySelector('[data-slot="session-state-icon"]')?.textContent,
    'Background tasks running',
    'the next message still waits for the task, so the Session keeps its ring'
  )
  assert.match(ui.container.textContent!, /Waiting for background tasks/)
  // The hold names the task that pins the runtime, in plain words (provider-runtime-lifetime spec).
  assert.match(ui.container.textContent!, /"npm run dev" is still running\. This sends when it ends\./)
  assert.doesNotMatch(ui.container.textContent!, /needs a restart/)
  const gate = engine.hold('dispatch')
  t.after(() => gate.release())
  const stopAndSend = button('Stop tasks and send')
  await click(stopAndSend)
  assert.equal(engine.dispatched.at(-1)?.kind, 'stopAllBackgroundTasks')
  assert.ok(stopAndSend.disabled)
  assert.ok(stopAndSend.querySelector('[data-slot="pending-icon"]'))
  await ui.act(async () => {
    gate.release()
    await settle()
  })
  assert.equal(stopAndSend.disabled, false)

  const readOutput = () => engine.calls.filter(({ name }) => name === 'read_background_task_output')
  assert.equal(readOutput().length, 0)
  const reveal = activeRow.querySelector<HTMLButtonElement>('[aria-expanded="false"]')!
  await click(reveal)
  assert.ok(activeRow.textContent!.includes(job.label), 'opening the compact row shows the original command')
  assert.equal(readOutput().at(-1)?.args.taskId, job.id)
  assert.match(activeRow.textContent!, /Could not read output\. Read interrupted/)
  failJobOutput = false
  await click(button('Retry', activeRow))
  assert.equal(readOutput().length, 2)
  assert.match(activeRow.textContent!, /Output appears when this command finishes/)
  assert.equal(activeRow.querySelector('[aria-label="Copy output"]'), null)
  await click(reveal)
  assert.equal(activeRow.querySelector('pre'), null)
  await click(button('Stop npm run dev', activeRow))
  assert.equal(engine.dispatched.at(-1)?.kind, 'stopBackgroundTask')

  await ui.act(async () => {
    engine.changeTurn(
      turnOverview(server.id, 'continuation', 2, 'completed', {
        origin: 'provider',
        userMessage: null,
        backgroundTaskId: ended.id,
        openingNotice: historyItem(server.id, 'continuation', 'opening', 0, {
          kind: 'notice',
          text: textValue('opening', 'Provider continued')
        }),
        noticeCount: 1
      })
    )
    await settle()
  })
  const continuation = ui.container.querySelector('[data-turn-id="continuation"]')!
  const endLine = continuation.querySelector('[data-slot="background-task-end-line"]')!
  assert.ok(endLine)
  assert.match(endLine.textContent!, /check exited with code 1 after 6m 19s/)
  assert.ok(engine.calls.some(({ name, args }) => name === 'read_background_tasks' && args.taskId === ended.id))
  await click(endLine.querySelector('button')!)
  assert.match(endLine.textContent!, /build failed/)
  assert.match(endLine.textContent!, /4 bytes dropped/)

  const inspectorTrigger = () => button('Session details, 1 background task')
  await click(inspectorTrigger())
  const inspector = () => ui.document.querySelector('[role="dialog"][aria-label="Session details"]')!
  const workspace = inspector().querySelector('[aria-label="Workspace"]')!
  assert.equal(workspace.querySelector('[title="/projects/server"]')?.textContent, 'server')
  // The branch is the checkout label that switches it, here and not under the card composer (GEN-290).
  const checkout = workspace.querySelector<HTMLButtonElement>('[data-slot="composer-checkout"]')!
  assert.equal(checkout.getAttribute('title'), 'Branch · main')
  assert.equal(ui.container.querySelector('[data-slot="composer"] [data-slot="composer-checkout"]'), null)
  engine.handlers.set('read_branches', () => ({
    workspace: '/projects/server',
    current: 'main',
    branches: [
      { name: 'main', current: true, worktree: null },
      { name: 'feature', current: false, worktree: null }
    ],
    unavailable: null
  }))
  const branchSearch = () => ui.document.querySelector('input[aria-label="Search branches"]')
  await click(checkout)
  assert.ok(branchSearch(), 'the branch list opens from the details')
  // Closing the details closes the list with them; it does not come back when they reopen.
  await click(inspectorTrigger())
  assert.equal(inspector(), null)
  await click(inspectorTrigger())
  assert.ok(inspector())
  assert.equal(branchSearch(), null)
  assert.match(inspector().textContent!, /1 ended/)
  assert.match(inspector().textContent!, /A · High/)
  assert.match(inspector().textContent!, /Context not reported yet/)
  assert.ok(engine.calls.some(({ name, args }) => name === 'read_workspace_changes' && args.countsOnly === true))
  await click(button('Stop npm run dev', inspector()))
  assert.equal(engine.dispatched.at(-1)?.kind, 'stopBackgroundTask')
  assert.equal(engine.dispatched.filter((command) => command.kind === 'stopBackgroundTask').length, 2)
  const show = inspector().querySelector<HTMLButtonElement>('button[aria-label$="Show in the conversation"]')!
  await click(show)
  assert.deepEqual(ui.scrolled, [{ id: job.id, block: 'center' }])
  await ui.act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0))
  })
  assert.ok(
    ui.document.activeElement === reveal,
    `focus landed on ${ui.document.activeElement?.outerHTML.slice(0, 200)}`
  )
  assert.ok(!inspector(), 'inspector closed')
  await ui.act(async () => {
    engine.emit({
      kind: 'backgroundTaskChanged',
      sessionId: server.id,
      task: { ...job, id: 'off-window', shortLabel: undefined, label: 'off-window task', turnId: 'unloaded' }
    })
    await settle()
  })
  await click(button('Session details, 2 background tasks'))
  await click(inspector().querySelector<HTMLButtonElement>('button[aria-label^="off-window task"]')!)
  assert.match(inspector().textContent!, /This task could not be found in the conversation/)
  assert.equal(ui.scrolled.length, 1)
  await ui.act(async () => {
    engine.changeTurn({
      ...engine.latestTurn(server.id)!,
      progress: { context: { usedTokens: 24, maxTokens: 100 }, tasks: null, usage: null }
    })
    await settle()
  })
  assert.match(inspector().textContent!, /24% context used/)
  assert.match(inspector().textContent!, /24 of 100/)
  const changes = button('Open Changes, 1 file', inspector())
  assert.match(changes.textContent!, /\+12/)
  assert.match(changes.textContent!, /-2|−2/)
  await click(changes)
  assert.ok(engine.calls.some(({ name, args }) => name === 'read_workspace_changes' && args.countsOnly === false))

  await ui.act(async () => {
    engine.emit({
      kind: 'backgroundTaskChanged',
      sessionId: server.id,
      task: { ...job, state: { kind: 'ended', reason: 'exited', exitCode: 0, atMs: Date.now() } }
    })
    await settle()
  })
  const standalone = owningTurnElement.querySelector('[data-slot="background-task-end-line"]')!
  assert.match(standalone.textContent!, /npm run dev exited with code 0/)
  assert.equal(owningTurnElement.querySelector('[data-slot="turn-work"]'), null)
  assert.ok(owningTurnElement.querySelector('[data-slot="session-turn"]')?.lastElementChild === standalone)
  await ui.act(async () => {
    engine.changeTurn(
      turnOverview(server.id, 'job-continuation', 3, 'working', {
        origin: 'provider',
        userMessage: null,
        backgroundTaskId: job.id
      })
    )
    await settle()
  })
  // Inspecting the older task released live following. Return to the new provider Turn explicitly.
  await click(button('Jump to latest'))
  assert.ok(
    !owningTurnElement.querySelector('[data-slot="background-task-end-line"]'),
    'the owning Turn omits the duplicate'
  )
  const continued = ui.container.querySelector('[data-turn-id="job-continuation"] [data-slot="session-turn"]')
  assert.match(continued?.firstElementChild?.textContent ?? '', /npm run dev exited with code 0/)
  assert.equal(ui.container.querySelectorAll('[data-slot="background-task-end-line"]').length, 2)

  await ui.act(async () => {
    await app.controller.select('folder')
    await settle()
  })
  await click(button('Session details'))
  assert.match(inspector().textContent!, /folderNo Git/)
  assert.equal(inspector().querySelector('[aria-label^="Open Changes"]'), null)
})

test('a saved reply folds commands that ended with its Turn and keeps later results outside', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const { id } = engine.addSession('build', { summary: {} })
  const turn = engine.latestTurn(id)!
  const tasks = ['build', 'lint', 'serve', 'probe'].map<BackgroundTask>((label, index) => ({
    id: label,
    turnId: turn.id,
    itemId: `command-${label}`,
    kind: 'command',
    label,
    startedAtMs: 2,
    state: {
      kind: 'ended',
      reason: 'exited',
      exitCode: index === 3 ? null : index === 0 ? 1 : 0,
      atMs: 11 - index,
      afterTurn: index === 2
    },
    outputRevision: 'done',
    outputWhileRunning: false
  }))
  const commands = tasks.map((task, index) =>
    historyItem(id, turn.id, task.itemId!, index + 1, {
      kind: 'commandExecution',
      work: {
        title: textValue(task.id, task.label),
        status: 'succeeded',
        output: textValue(`${task.id}:output`, ''),
        outputDroppedBytes: 0,
        changeCount: 0
      }
    })
  )
  const answer = historyItem(id, turn.id, 'answer', 5, { text: textValue('reply', 'Build failed.') })
  engine.items.set(turn.id, [...commands, answer])
  engine.changeTurn({ ...turn, settledAtMs: 10, itemCount: 6, finalAssistantMessage: answer })
  engine.handlers.set('read_background_tasks', () => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId: id,
    tasks
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(id)
    await settle()
  })
  const shown = ui.container.querySelector('[data-turn-id="build-t1"]')!
  assert.match(shown.textContent!, /Build failed\./)
  assert.equal(shown.querySelectorAll('[data-slot="background-task-end-line"]').length, 1)
  assert.match(shown.textContent!, /serve exited with code 0/)
  await ui.act(async () => {
    shown.querySelector<HTMLButtonElement>('[data-slot="turn-line"]')!.click()
    await settle()
  })
  const work = shown.querySelector('[data-slot="turn-work"]')!
  // Ended commands share one run; the task's own end counts, not how the call was reported.
  assert.equal(work.querySelectorAll('[data-slot="tool-run"]').length, 1)
  assert.match(work.textContent!, /Ran 4 commands\s*· 1 outcome unconfirmed\s*· 1 failed/)
  assert.equal(work.querySelector('[data-background-task-id]'), null)
  await ui.act(async () => {
    work.querySelector<HTMLButtonElement>('[data-slot="tool-run"] button')!.click()
    await settle()
  })
  assert.match(work.querySelector('[data-background-task-id="build"]')!.textContent!, /exit 1/)
  assert.match(work.querySelector('[data-background-task-id="lint"]')!.textContent!, /exit 0/)
})

test('the inspector focuses a paged-out task and keeps the reading position when a task is missing', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, turnOverview } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['long'] })
  engine.addSession('long', { turns: 9, summary: {} })
  const task: BackgroundTask = {
    id: 'old-job',
    turnId: 'long-t3',
    itemId: 'old-command',
    label: 'Old command',
    kind: 'command',
    startedAtMs: Date.now(),
    state: { kind: 'running' },
    outputRevision: '1',
    outputWhileRunning: false
  }
  engine.handlers.set('read_background_tasks', () => ({
    epoch: engine.snapshot.epoch,
    sequence: engine.snapshot.sequence,
    sessionId: 'long',
    tasks: [task, { ...task, id: 'missing', turnId: 'missing-turn', label: 'Missing command' }]
  }))
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  // jsdom has no layout. Give every Turn one viewport and implement the two native scroll operations.
  const proto = ui.document.defaultView!.HTMLElement.prototype
  const actualBounds = proto.getBoundingClientRect
  const actualScrollIntoView = proto.scrollIntoView
  const scroller = () => ui.container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
  const turns = () => [...ui.container.querySelectorAll<HTMLElement>('[data-turn-id]')]
  const viewport = 400
  Object.defineProperties(proto, {
    scrollHeight: {
      configurable: true,
      get() {
        return this === scroller() ? turns().length * viewport : 0
      }
    },
    clientHeight: {
      configurable: true,
      get() {
        return this === scroller() ? viewport : 0
      }
    }
  })
  proto.scrollTo = function (options: ScrollToOptions | number = {}) {
    if (this === scroller() && typeof options !== 'number')
      this.scrollTop = Math.min(options.top ?? 0, Math.max(0, this.scrollHeight - viewport))
  }
  proto.getBoundingClientRect = function () {
    if (this === scroller()) return DOMRect.fromRect({ height: viewport, width: 800 })
    const index = turns().indexOf(this)
    return index < 0
      ? actualBounds.call(this)
      : DOMRect.fromRect({ y: index * viewport - scroller().scrollTop, height: viewport, width: 800 })
  }
  proto.scrollIntoView = function (options?: ScrollIntoViewOptions) {
    actualScrollIntoView.call(this, options)
    const row = this.closest<HTMLElement>('[data-turn-id]')
    if (row) scroller().scrollTop = turns().indexOf(row) * viewport
  }
  await ui.act(async () => {
    await app.controller.select('long')
    await settle()
  })
  assert.equal(turns().at(-1)?.dataset.turnId, 'long-t9')
  assert.equal(scroller().scrollTop, 2 * viewport)
  assert.equal(ui.container.querySelector('[data-background-task-id="old-job"]'), null)
  const click = async (selector: string) =>
    ui.act(async () => {
      const button = ui.document.querySelector<HTMLButtonElement>(selector)
      assert.ok(button, selector)
      button.click()
      await settle()
    })
  await click('button[aria-label^="Session details,"]')
  await click('button[aria-label^="Missing command,"]')
  assert.match(
    ui.document.querySelector('[role="dialog"]')?.textContent ?? '',
    /could not be found in the conversation/
  )
  assert.equal(scroller().scrollTop, 2 * viewport)
  assert.equal(turns().length, 3)
  const held = engine.hold('read_session_history')
  t.after(() => held.release())
  await click('button[aria-label^="Old command,"]')
  assert.match(ui.document.querySelector('[role="dialog"]')?.textContent ?? '', /Finding the task/)
  await click('button[aria-label^="Session details,"]')
  await ui.act(async () => {
    held.release()
    await settle()
  })
  assert.deepEqual(
    turns().map((turn) => turn.dataset.turnId),
    ['long-t7', 'long-t8', 'long-t9']
  )
  assert.equal(scroller().scrollTop, 2 * viewport, 'dismissing the inspector cancels the jump')
  await click('button[aria-label^="Session details,"]')
  await click('button[aria-label^="Old command,"]')
  await ui.act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0))
  })
  const row = ui.container.querySelector('[data-background-task-id="old-job"]')!
  assert.ok(row && ui.document.activeElement === row.querySelector('button[aria-expanded]'))
  assert.equal(ui.document.querySelector('[role="dialog"]'), null)
  assert.deepEqual(
    turns().map((turn) => turn.dataset.turnId),
    ['long-t2', 'long-t3', 'long-t4']
  )
  assert.equal(scroller().scrollTop, viewport)
  assert.match(ui.container.textContent!, /Jump to latest/)
  await ui.act(async () => {
    engine.changeTurn(turnOverview('long', 'next', 10, 'working', {}))
    await settle()
  })
  assert.equal(scroller().scrollTop, viewport, 'later work does not reclaim the reading position')
  assert.equal(ui.document.activeElement, row.querySelector('button[aria-expanded]'))
})

test('the held queue preserves attachment inspection, captions, settings and delete', async (t) => {
  const ui = await renderApp(t)
  const { QueuedMessages } = await import('../src/components/composer/queued-messages')
  const actions: string[] = []
  const render = (busy: boolean, reason?: string) =>
    ui.render(
      <QueuedMessages
        messages={[
          {
            id: 'note',
            text: 'Please review',
            caption: 'Attachment unavailable',
            attachments: [{ id: 'file', name: 'notes.txt', kind: 'file', status: 'unavailable' }]
          },
          { id: 'next', text: 'Next', settingsLabel: 'A · high' }
        ]}
        canSteer={false}
        onSteer={() => assert.fail('held messages cannot steer after the Turn settles')}
        onDelete={(id) => actions.push(id)}
        onInspectAttachment={(id, attachment) => actions.push(`${id}:${attachment}`)}
        held={{ reason, busy, onStopTasksAndSend: () => actions.push('stop') }}
      />
    )
  await render(false, '2 background tasks are still running. This sends when they end.')
  assert.match(ui.container.textContent!, /Waiting for background tasks/)
  assert.match(ui.container.textContent!, /2 background tasks are still running/)
  assert.match(ui.container.textContent!, /Please reviewnotes\.txtAttachment unavailable/)
  assert.match(ui.container.textContent!, /NextA · high/)
  const stop = [...ui.container.querySelectorAll('button')].find(
    (target) => target.textContent === 'Stop tasks and send'
  )!
  await ui.act(async () => {
    ui.container.querySelector<HTMLButtonElement>('button[aria-label="Inspect notes.txt"]')!.click()
    ui.container.querySelector<HTMLButtonElement>('button[aria-label="Delete queued message"]')!.click()
    stop.click()
  })
  assert.deepEqual(actions, ['note:file', 'note', 'stop'])
  await render(true)
  assert.ok(stop.disabled)
  assert.ok(stop.querySelector('[data-slot="pending-icon"]'))
  assert.match(ui.container.textContent!, /Sends when they end\./)
})

test('empty background output describes when each kind can report output', async () => {
  const { backgroundTaskOutput } = await import('../src/screens/background-task-mapping')
  const task: BackgroundTask = {
    id: 'task',
    turnId: null,
    itemId: null,
    kind: 'command',
    label: 'task',
    startedAtMs: 0,
    state: { kind: 'running' },
    outputRevision: '1',
    outputWhileRunning: false
  }
  const output = { tail: '', revision: '1', droppedBytes: '0', loading: false }
  for (const [kind, noun] of [
    ['command', 'command'],
    ['agent', 'agent'],
    ['other', 'task']
  ] as const) {
    assert.deepEqual(backgroundTaskOutput({ ...task, kind }, output).outputStatus, {
      message: `Output appears when this ${noun} finishes.`
    })
  }
  assert.deepEqual(backgroundTaskOutput({ ...task, outputWhileRunning: true }, output).outputStatus, {
    message: 'No output yet.'
  })
  assert.deepEqual(
    backgroundTaskOutput(
      {
        ...task,
        state: { kind: 'ended', reason: 'exited', atMs: 0, exitCode: 0 }
      },
      output
    ).outputStatus,
    { message: 'No output reported.' }
  )
})
