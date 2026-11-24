import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  BackgroundTask,
  Command,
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
  addSession(id: string, options: { summary: Partial<SessionSummary> }): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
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
  const scrolled: string[] = []
  window.HTMLElement.prototype.scrollTo = () => {}
  window.HTMLElement.prototype.scrollIntoView = function () {
    if (this.dataset.backgroundTaskId) scrolled.push(this.dataset.backgroundTaskId)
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
  const server = engine.addSession('server', { summary: { workspace: '/projects/server' } })
  engine.addSession('folder', { summary: { workspace: '/projects/folder' } })
  const stateFor = (patch: Partial<typeof server>, hasBackgroundTasks = true) =>
    sessionRow({ ...server, ...patch }, (id) => id, hasBackgroundTasks).state
  assert.equal(stateFor({ latestTurnStatus: 'working' }), 'working')
  assert.equal(stateFor({ latestTurnStatus: 'stopping' }), 'working')
  assert.equal(stateFor({ latestTurnStatus: 'failed' }), 'background')
  assert.equal(stateFor({ latestTurnStatus: 'working', pendingRequests: 1 }), 'needs-approval')
  assert.equal(stateFor({ latestTurnStatus: 'working', pendingRequests: 1, pendingQuestions: 1 }), 'needs-answer')
  assert.equal(stateFor({}, false), 'done')
  const job: BackgroundTask = {
    id: 'job',
    turnId: 'server-t1',
    itemId: 'start',
    kind: 'command',
    label: 'npm run dev',
    startedAtMs: Date.now() - 12000,
    state: { kind: 'running' },
    outputRevision: 'running',
    outputWhileRunning: false
  }
  const ended: BackgroundTask = {
    ...job,
    id: 'older',
    itemId: null,
    label: 'check',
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
  engine.handlers.set('read_background_task_output', ({ taskId }) =>
    taskId === job.id
      ? { tail: '', revision: 'running', droppedBytes: '0' }
      : { tail: 'build failed', revision: 'ended', droppedBytes: '4' }
  )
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
  const activeRow = ui.container.querySelector('[data-background-task-id="job"]')!
  assert.ok(activeRow, 'the task stays visible below the folded Turn')
  assert.match(activeRow.textContent!, /running\s*\d+s/)
  assert.match(ui.container.querySelector('[data-session-row-id="server"]')!.textContent!, /Background tasks running/)
  assert.match(ui.container.textContent!, /Waiting for background tasks/)
  await click(button('Stop tasks and send'))
  assert.equal(engine.dispatched.at(-1)?.kind, 'stopAllBackgroundTasks')

  const readOutput = () => engine.calls.filter(({ name }) => name === 'read_background_task_output')
  assert.equal(readOutput().length, 0)
  const reveal = activeRow.querySelector<HTMLButtonElement>('[aria-expanded="false"]')!
  await click(reveal)
  assert.equal(readOutput().at(-1)?.args.taskId, job.id)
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
  assert.ok(workspace.querySelector('[title="main"]')?.closest('.select-text'))
  assert.match(inspector().textContent!, /1 ended/)
  assert.match(inspector().textContent!, /A · High/)
  assert.match(inspector().textContent!, /Context not reported yet/)
  assert.ok(engine.calls.some(({ name, args }) => name === 'read_workspace_changes' && args.countsOnly === true))
  await click(button('Stop npm run dev', inspector()))
  assert.equal(engine.dispatched.at(-1)?.kind, 'stopBackgroundTask')
  assert.equal(engine.dispatched.filter((command) => command.kind === 'stopBackgroundTask').length, 2)
  const show = inspector().querySelector<HTMLButtonElement>('button[aria-label$="Show in the conversation"]')!
  await click(show)
  assert.deepEqual(ui.scrolled, [job.id])
  await click(inspectorTrigger())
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
    await app.controller.select('folder')
    await settle()
  })
  await click(button('Session details'))
  assert.match(inspector().textContent!, /folderNo Git/)
  assert.equal(inspector().querySelector('[aria-label^="Open Changes"]'), null)
})

test('the held queue preserves attachment inspection, captions, settings and delete', async (t) => {
  const ui = await renderApp(t)
  const { QueuedMessages } = await import('../src/components/composer/queued-messages')
  const actions: string[] = []
  const render = (busy: boolean) =>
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
        held={{ reason: 'Codex needs a restart.', busy, onStopTasksAndSend: () => actions.push('stop') }}
      />
    )
  await render(false)
  assert.match(ui.container.textContent!, /Waiting for background tasks/)
  assert.match(ui.container.textContent!, /Codex needs a restart/)
  assert.match(ui.container.textContent!, /Please reviewAttachment unavailable/)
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
})
