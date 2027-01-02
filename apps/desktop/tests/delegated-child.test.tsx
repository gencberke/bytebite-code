import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  ApprovalRequest,
  Command,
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
 * A delegated child through the real app on the scripted connection (GEN-69): its line in the
 * parent's Turn is its title with its own provider's mark and follows it, its approval is answered
 * from the parent as the child's own Request, the Subagents tab reads its own Session's history and
 * shows its model with its effort, the parent's row shows it as background work once the parent's
 * own Turn has ended, its result opens one delivery Turn, Open session goes to it, and the sidebar
 * never lists it (D-77).
 */

const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
type CallArgs = { command?: Command; sessionId?: string; turnId?: string; window?: unknown }
type Engine = {
  snapshot: Snapshot
  addSession(
    id: string,
    options: { summary: Partial<SessionSummary>; turns?: number; status?: TurnOverview['status'] }
  ): SessionSummary
  latestTurn(id: string): TurnOverview | null
  changeTurn(turn: TurnOverview): void
  emit(update: EngineUpdate): void
  resync(): void
  hold(match: string): { release(): void }
  fail(match: (call: { name: string; args: CallArgs }) => boolean, error: unknown): () => void
  decide: (command: { kind: string }) => string | undefined
  items: Map<string, HistoryItem[]>
  controls: Map<string, Partial<Pick<SessionControl, 'pendingRequests' | 'runtimePresent'>>>
  calls: { name: string; args: CallArgs }[]
  dispatched: Command[]
}
type Harness = {
  ScriptedEngine: new (snapshot: Partial<Snapshot>) => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
  settle(): Promise<void>
  historyItem(id: string, turnId: string, itemId: string, position: number, patch: Partial<HistoryItem>): HistoryItem
  textValue(id: string, preview: string): HistoryTextValue
  turnOverview(
    sessionId: string,
    id: string,
    position: number,
    status: TurnOverview['status'],
    patch: Partial<TurnOverview>
  ): TurnOverview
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
    act,
    render: (body: React.ReactNode) => act(async () => root.render(<TooltipProvider>{body}</TooltipProvider>))
  }
}

test('a delegated child is followed, answered and opened from its parent, never listed on its own', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { SidebarPane } = await import('../src/screens/session-list-panes')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue, turnOverview } = (await import(
    harnessUrl
  )) as Harness
  const engine = new ScriptedEngine({})
  let parent = engine.addSession('parent', {
    status: 'working',
    summary: { title: 'Queue work', workspace: '/projects/queue', provider: 'Codex', runningDelegatedTasks: 1 }
  })
  const title = 'Review the queue change'
  let child = engine.addSession('child', {
    status: 'working',
    summary: {
      title,
      workspace: '/projects/queue',
      provider: 'Claude',
      providerInstance: 'claude',
      createdBySessionId: parent.id,
      delegatedBy: { parentSessionId: parent.id, taskId: 'task-1' }
    }
  })
  const parentTurn = engine.latestTurn(parent.id)!
  const childTurn = engine.latestTurn(child.id)!
  const startedAtMs = Date.now() - 135_000
  const delegated: Subagent = {
    origin: 'delegated',
    taskId: 'task-1',
    childSessionId: child.id,
    providerInstance: 'claude',
    provider: 'Claude',
    state: 'running',
    title,
    role: 'review',
    brief: 'Review the pause and resume change on this branch for missed restart cases. Report findings only.',
    model: 'claude-haiku-5-5',
    effort: 'high',
    background: false,
    startedAtMs,
    unreported: []
  }
  let entry = historyItem(parent.id, parentTurn.id, 'entry', 1, {
    kind: 'subagent',
    completed: false,
    subagent: delegated
  })
  engine.items.set(parentTurn.id, [entry])
  engine.items.set(childTurn.id, [
    historyItem(child.id, childTurn.id, 'child-read', 1, {
      kind: 'tool',
      completed: true,
      work: {
        title: textValue('child-read:title', 'Read crates/bytebite-code-queue/src/lib.rs'),
        status: 'succeeded',
        output: textValue('child-read:output', ''),
        outputDroppedBytes: 0,
        changeCount: 0
      }
    })
  ])

  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(
    <>
      <SidebarPane
        controller={app.controller}
        onRenameDone={() => undefined}
        onSelect={(id) => void app.controller.select(id)}
        onNew={() => undefined}
        onAddProject={() => undefined}
        sessionActions={() => ({
          onRename() {},
          onTogglePin() {},
          onToggleUnread() {},
          onDelete() {}
        })}
      />
      <SessionScreen controller={app.controller} />
    </>
  )
  await ui.act(async () => {
    await app.controller.select(parent.id)
    await settle()
  })
  const act = (change: () => void) =>
    ui.act(async () => {
      change()
      await settle()
    })
  const click = (target: Element) => act(() => (target as HTMLElement).click())
  const changeEntry = (patch: Partial<Subagent>, completed = false) => {
    entry = { ...entry, completed, subagent: { ...entry.subagent!, ...patch } }
    engine.items.set(parentTurn.id, [entry])
    engine.emit({ kind: 'itemChanged', sessionId: parent.id, item: entry })
  }
  const changeSession = (summary: SessionSummary) => {
    engine.snapshot = {
      ...engine.snapshot,
      sessions: engine.snapshot.sessions.map((row) => (row.id === summary.id ? summary : row))
    }
    engine.emit({ kind: 'sessionChanged', session: summary })
  }
  const turnElement = (id: string) => ui.container.querySelector(`[data-turn-id="${id}"]`)!
  const line = () => turnElement(parentTurn.id).querySelector('[data-slot="child-work-row"][data-child-id="entry"]')!
  const sidebarRow = (id: string) => ui.container.querySelector(`[data-session-row-id="${id}"]`)

  // The child shows only inside its parent (D-77).
  assert.ok(sidebarRow(parent.id), 'the parent is listed')
  assert.equal(sidebarRow(child.id), null, 'its delegated child is not')

  // One line in the parent's Turn: the task's title alone, with the child's own provider's mark.
  assert.match(line().textContent!, new RegExp(`^Claude${title}`), "the mark's name, then the title")
  assert.doesNotMatch(line().textContent!, /\bTask\b|\breview\b/, 'no kind or role before the title')
  assert.match(line().textContent!, /running$/)
  assert.ok(line().querySelector('[data-slot="provider-mark"][title="Claude"]'), "the child's mark, not Codex's")
  assert.equal(line().querySelector('[data-slot="provider-mark"][title="Codex"]'), null)

  await act(() => changeEntry({ progress: 'Running /bin/zsh -lc pwd' }))
  assert.match(line().textContent!, /running$/, 'a shell wrapper is no activity')
  await act(() => changeEntry({ lastMessage: 'The queue resumes twice.' }))
  assert.match(line().textContent!, /The queue resumes twice\.$/)
  await act(() => changeEntry({ progress: 'Reading crates/bytebite-code-queue/src/pause.rs' }))
  assert.match(line().textContent!, /pause\.rs$/, 'its latest tool call says what it does now')
  assert.doesNotMatch(line().textContent!, /resumes twice|zsh/)

  // The child waits on an approval: its parent waits, and shows the child's own Request.
  const approval: ApprovalRequest = {
    question: null,
    id: 'child-approval',
    turnId: childTurn.id,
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
    uncertain: false
  }
  await act(() => {
    engine.controls.set(child.id, { pendingRequests: [approval] })
    changeSession((child = { ...child, pendingRequests: 1 }))
    changeSession(
      (parent = {
        ...parent,
        childRequests: [{ sessionId: child.id, itemId: 'entry', requests: 1, questions: 0 }]
      })
    )
  })
  assert.match(line().textContent!, /awaiting approval/)
  assert.equal(sidebarRow(parent.id)!.getAttribute('data-session-state'), 'needs-approval', 'the parent waits')
  const card = () => ui.container.querySelector('[data-request-id="child-approval"]')
  assert.ok(card(), "the child's approval shows in the parent's dock")
  assert.equal(card()!.getAttribute('data-request-session-id'), child.id)
  assert.match(card()!.textContent!, new RegExp(`${title}: Run this command\\?`), 'naming the child')
  const allow = [...card()!.querySelectorAll('button')].find((button) => /Allow/.test(button.textContent!))!
  await click(allow)
  const answers = engine.dispatched.filter((command) => command.kind === 'answerRequest')
  assert.deepEqual(
    answers.map(({ sessionId, requestId, optionId }) => ({ sessionId, requestId, optionId })),
    [{ sessionId: child.id, requestId: 'child-approval', optionId: 'allow' }],
    "one answer, to the child's own Request"
  )
  await act(() => {
    engine.controls.set(child.id, { pendingRequests: [] })
    changeSession((child = { ...child, pendingRequests: 0 }))
    changeSession((parent = { ...parent, childRequests: undefined }))
  })
  assert.equal(card(), null, 'the answered Request leaves the parent')
  assert.match(line().textContent!, /pause\.rs$/)

  // The line opens the child in the Subagents tab, which reads the child Session's own history.
  await click(line().querySelector('button')!)
  const panel = () => ui.container.querySelector('[data-slot="child-work-panel"][data-child-id="entry"]')!
  assert.ok(panel(), "the line opens the child's detail")
  const childReads = (name: string) =>
    engine.calls.filter((call) => call.name === name && call.args.sessionId === child.id)
  assert.ok(childReads('read_session_history').length > 0, "the child's Turns are read from its own Session")
  assert.ok(childReads('read_turn_items').length > 0, 'and its work, Turn by Turn')
  assert.equal(
    engine.calls.filter((call) => call.name === 'read_subagent_activity').length,
    0,
    'never as a provider child of the parent'
  )
  assert.match(panel().textContent!, /Activity\s*Used 1 tool/, "the child's own work shows as its activity")
  const metadata = panel().querySelector('dl')!
  assert.deepEqual(
    [...metadata.querySelectorAll('div')].map((field) => [
      field.querySelector('dt')?.textContent?.replace('·', ''),
      field.querySelector('dd')?.textContent
    ]),
    [
      ['Model', 'Haiku 5.5'],
      ['Effort', 'High']
    ]
  )
  assert.ok(!metadata.closest('[data-history-scroll]'), 'the child configuration stays visible when activity scrolls')
  assert.ok(panel().querySelector('[data-slot="provider-mark"][title="Claude"]'))

  // The parent's Turn ends while the child runs: it stays in view and lights Session details, and
  // the parent's row keeps saying Working, since its work goes on (GEN-319).
  assert.equal(sidebarRow(parent.id)!.getAttribute('data-session-state'), 'working')
  await act(() => {
    engine.changeTurn({ ...engine.latestTurn(parent.id)!, status: 'completed', settledAtMs: Date.now() })
    changeSession((parent = { ...parent, latestTurnStatus: 'completed' }))
  })
  assert.ok(
    ui.container.querySelector('button[aria-label="Session details, 1 subagent running"]'),
    'a child running after its Turn lights Session details'
  )
  assert.equal(sidebarRow(parent.id)!.getAttribute('data-session-state'), 'working', 'its agent still works')

  // A question from the child still wins over the mark.
  await act(() =>
    changeSession(
      (parent = { ...parent, childRequests: [{ sessionId: child.id, itemId: 'entry', requests: 1, questions: 1 }] })
    )
  )
  assert.equal(sidebarRow(parent.id)!.getAttribute('data-session-state'), 'needs-answer')
  await act(() => changeSession((parent = { ...parent, childRequests: undefined })))
  assert.equal(sidebarRow(parent.id)!.getAttribute('data-session-state'), 'working')

  // The parent's agent is told that the child asks, in a message of its own: the reader is shown
  // what the child asked, never the ids that message gives the agent, in the queue and in the Turn.
  const noticeText = `Your delegated task ${title} asks: Which branch? Read it with task_status (task_id task-1) and answer it with task_answer (request_id child-question).`
  const asked = { taskTitle: title, kind: 'question' as const }
  await act(() =>
    changeSession(
      (parent = {
        ...parent,
        queue: {
          ...parent.queue,
          entries: [
            {
              id: 'notice-entry',
              text: noticeText,
              senderSessionId: child.id,
              childRequestId: 'child-question',
              childRequest: asked,
              modelSelection: parent.latestModelSelection,
              runtimeMode: 'full-access',
              workModes: null
            }
          ]
        }
      })
    )
  )
  const tray = () => ui.container.querySelector('[data-slot="queued-messages"]')
  assert.match(tray()!.textContent!, new RegExp(`${title} asked a question`), 'the queue names what the child asked')
  assert.doesNotMatch(tray()!.textContent!, /task_status|request_id/, 'and not the ids')
  await act(() => {
    changeSession((parent = { ...parent, queue: { ...parent.queue, entries: [] } }))
    engine.changeTurn(
      turnOverview(parent.id, 'parent-notice', 2, 'completed', {
        origin: 'user',
        userMessage: historyItem(parent.id, 'parent-notice', 'notice-message', 2, {
          kind: 'userMessage',
          text: textValue('notice-message:text', noticeText),
          senderSessionId: child.id,
          childRequest: asked
        })
      })
    )
  })
  const notice = turnElement('parent-notice')
  assert.equal(!!notice.querySelector('[data-slot="user-message"]'), false, "not drawn as the user's message")
  const askedLine = notice.querySelector('[data-slot="child-work-end-line"]')!
  assert.match(askedLine.textContent!, new RegExp(`^Claude${title} asked a question$`), 'the child and what it asked')
  assert.equal(askedLine.querySelector('[data-slot="child-work-mark"]')!.getAttribute('data-state'), null, 'no state')
  assert.doesNotMatch(notice.textContent!, /task_status|request_id/)

  // The child settles and its result is delivered once, by a Turn that names it.
  await act(() => {
    changeEntry(
      { state: 'completed', progress: undefined, result: 'No missed restart cases.', endedAtMs: Date.now() },
      true
    )
    engine.changeTurn(
      turnOverview(parent.id, 'parent-delivery', 3, 'working', {
        origin: 'provider',
        userMessage: null,
        openingNotice: historyItem(parent.id, 'parent-delivery', 'delivery-notice', 3, {
          kind: 'notice',
          text: textValue('delivery-notice:text', `Delegated task ended: ${title}`)
        }),
        delegatedTaskIds: ['task-1'],
        limitContinuation: { turnId: 'limited-delivery', automatic: true }
      })
    )
  })
  const delivery = turnElement('parent-delivery')
  assert.match(delivery.textContent!, /Resumed automatically after the usage limit reset/)
  assert.equal(delivery.querySelector('[data-slot="user-message"]'), null)
  const endLines = delivery.querySelectorAll('[data-slot="child-work-end-line"]')
  assert.equal(endLines.length, 1, 'the delivery names its child once')
  assert.match(endLines[0]!.textContent!, new RegExp(`^Claude${title} finished`), 'named by its title alone')
  assert.doesNotMatch(delivery.textContent!, /Delegated task ended/, 'not as a bare notice')
  assert.equal(
    ui.container.querySelectorAll('[data-slot="child-work-end-line"]').length,
    2,
    'beside the line of what the child asked'
  )
  assert.match(panel().textContent!, /No missed restart cases\./, 'the detail shows the result')

  assert.deepEqual(
    [...panel().querySelectorAll('h4')].map((heading) => heading.textContent),
    ['Brief', 'Result', 'Activity'],
    'the answer follows its assignment before the tool history'
  )

  // Open session goes to the child, which still is no sidebar row.
  const open = [...panel().querySelectorAll('button')].find((button) => /Open session/.test(button.textContent!))!
  assert.ok(open, 'the detail offers Open session')
  await click(open)
  assert.equal(app.controller.read().selected, child.id, 'Open session opens the child')
  assert.equal(sidebarRow(child.id), null, 'and the child stays off the sidebar')
})

test("a delegated child's later Turns load in the Subagents tab, on a budget apart from its parent's", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, turnOverview, textValue } = (await import(
    harnessUrl
  )) as Harness
  const engine = new ScriptedEngine({})
  const parent = engine.addSession('parent', {
    status: 'working',
    summary: { title: 'Queue work', workspace: '/projects/queue', provider: 'Codex', runningDelegatedTasks: 1 }
  })
  // Five settled Turns: more than one window of the child's history, and short enough to fit
  // the panel without scrolling.
  const child = engine.addSession('child', {
    turns: 5,
    summary: {
      title: 'Review',
      workspace: '/projects/queue',
      provider: 'Claude',
      providerInstance: 'claude',
      createdBySessionId: parent.id,
      delegatedBy: { parentSessionId: parent.id, taskId: 'task-1' }
    }
  })
  const conversationTurn = (position: number, status: 'working' | 'completed') => {
    const id = `child-t${position}`
    const prompt = historyItem(child.id, id, `${id}-user`, 0, {
      kind: 'userMessage',
      senderSessionId: parent.id,
      text: textValue(`${id}-prompt`, `Review patch ${position}`)
    })
    const answer = historyItem(child.id, id, `${id}-answer`, 1, {
      text: textValue(`${id}-reply`, `Findings ${position}`),
      completed: status === 'completed'
    })
    engine.items.set(id, [prompt, answer])
    engine.changeTurn(
      turnOverview(child.id, id, position, status, {
        itemCount: 2,
        userMessage: prompt,
        finalAssistantMessage: answer.completed ? answer : null
      })
    )
  }
  for (let position = 1; position <= 5; position++) conversationTurn(position, 'completed')
  const parentTurn = engine.latestTurn(parent.id)!
  engine.items.set(parentTurn.id, [
    historyItem(parent.id, parentTurn.id, 'entry', 1, {
      kind: 'subagent',
      completed: false,
      subagent: {
        origin: 'delegated',
        taskId: 'task-1',
        childSessionId: child.id,
        providerInstance: 'claude',
        provider: 'Claude',
        state: 'running',
        title: 'Review',
        background: false,
        startedAtMs: Date.now(),
        unreported: []
      }
    })
  ])
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(parent.id)
    await settle()
  })
  const parentRetained = app.controller.historyBudget.usage()
  const line = ui.container.querySelector('[data-slot="child-work-row"][data-child-id="entry"]')!
  await ui.act(async () => {
    line.querySelector('button')!.click()
    await settle()
  })
  await ui.act(async () => {
    for (let step = 0; step < 4; step++) await settle()
  })
  const read = new Set(
    engine.calls
      .filter((call) => call.name === 'read_turn_items' && call.args.sessionId === child.id)
      .map((call) => call.args.turnId)
  )
  assert.deepEqual(
    [...read].sort(),
    ['child-t1', 'child-t2', 'child-t3', 'child-t4', 'child-t5'],
    "every Turn of the child's is read once its earlier ones show"
  )
  assert.deepEqual(
    app.controller.historyBudget.usage(),
    parentRetained,
    "the child's history counts against a budget of its own, never the parent timeline's"
  )

  const messages = () =>
    ui.container.querySelector('[data-slot="child-work-scroll"]')!.textContent!.match(/Review patch \d|Findings \d/g)
  const earlier = [1, 2, 3, 4, 5].flatMap((n) => [`Review patch ${n}`, `Findings ${n}`])
  assert.deepEqual(messages(), earlier)
  assert.equal(
    ui.container.querySelector('[data-slot="child-work-scroll"] [data-slot="message-sender"] button')?.textContent,
    parent.title
  )
  for (const state of ['working', 'completed'] as const) {
    await ui.act(async () => {
      conversationTurn(6, state)
      await settle()
    })
    assert.deepEqual(messages(), [...earlier, 'Review patch 6', 'Findings 6'], state)
  }

  // A connection gap reads the open child's history again from the snapshot that ends the gap,
  // never from the snapshot the gap made stale (sixth outside review).
  const historyReads = () =>
    engine.calls.filter((call) => call.name === 'read_session_history' && call.args.sessionId === child.id).length
  const reconnect = engine.hold('connect')
  const beforeGap = historyReads()
  await ui.act(async () => {
    engine.resync()
    for (let step = 0; step < 4; step++) await settle()
  })
  assert.equal(historyReads(), beforeGap, "nothing reads the child's history while the gap lasts")
  await ui.act(async () => {
    reconnect.release()
    for (let step = 0; step < 4; step++) await settle()
  })
  assert.ok(historyReads() > beforeGap, "the snapshot that ends the gap reads the child's history again")
  assert.ok(
    ui.container.querySelector('[data-slot="child-work-panel"][data-child-id="entry"] [data-history-entry]'),
    "and the child's Turns show again"
  )
})

test("a lost answer receipt locks a delegated child's question until retry is refused", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  let parent = engine.addSession('parent', {
    status: 'working',
    summary: { title: 'Queue work', workspace: '/projects/queue', provider: 'Codex', runningDelegatedTasks: 1 }
  })
  const child = engine.addSession('child', {
    status: 'working',
    summary: {
      title: 'Review',
      workspace: '/projects/queue',
      provider: 'Claude',
      providerInstance: 'claude',
      createdBySessionId: parent.id,
      delegatedBy: { parentSessionId: parent.id, taskId: 'task-1' },
      pendingRequests: 1,
      pendingQuestions: 1
    }
  })
  const question: ApprovalRequest = {
    question: {
      questions: [
        {
          id: 'crate',
          prompt: 'Which crate should I test?',
          options: [
            { id: 'engine', label: 'bytebite-code-engine' },
            { id: 'provider', label: 'bytebite-code-provider' }
          ],
          multiSelect: false,
          allowFreeText: false,
          optional: false
        }
      ],
      answers: null
    },
    id: 'child-question',
    turnId: engine.latestTurn(child.id)!.id,
    providerReference: 'question-1',
    itemId: null,
    title: 'Which crate?',
    subject: '',
    isCommand: false,
    reason: '',
    scope: '',
    details: '',
    options: [],
    status: 'pending',
    selectedOption: null,
    responseSubmitted: false,
    uncertain: false
  }
  engine.controls.set(child.id, { pendingRequests: [question] })
  parent = { ...parent, childRequests: [{ sessionId: child.id, itemId: 'entry', requests: 1, questions: 1 }] }
  engine.snapshot = {
    ...engine.snapshot,
    sessions: engine.snapshot.sessions.map((row) => (row.id === parent.id ? parent : row))
  }
  // The parent's agent answered first: the user's answer is refused.
  engine.decide = (command) =>
    command.kind === 'answerQuestion' ? 'That Request was answered already; the first answer stands.' : undefined
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(parent.id)
    await settle()
  })
  const button = (label: RegExp) => {
    const card = ui.container.querySelector('[data-question-request="child-question"]')
    assert.ok(card, "the child's question shows in the parent's dock")
    const found = [...card.querySelectorAll<HTMLButtonElement>('button')].find((item) => label.test(item.textContent!))
    assert.ok(found, `question action ${label}`)
    return found
  }
  const choose = (label: RegExp) =>
    ui.act(async () => {
      button(label).click()
      await settle()
    })
  const answerCommands = () => engine.dispatched.filter((command) => command.kind === 'answerQuestion')
  await choose(/bytebite-code-engine/)
  const restoreReceipts = engine.fail(
    ({ name, args }) => name === 'dispatch' && args.command?.kind === 'answerQuestion',
    new Error('Receipt lost')
  )
  await choose(/^Submit$/)
  restoreReceipts()
  await ui.act(async () => {
    await app.controller.select()
    await settle()
    await app.controller.select(parent.id)
    await settle()
  })
  assert.equal(button(/bytebite-code-engine/).getAttribute('aria-checked'), 'true')
  assert.equal(button(/bytebite-code-engine/).disabled, true, 'the selected original answer remains locked')
  assert.equal(button(/bytebite-code-provider/).disabled, true, 'the user cannot edit another answer')
  await choose(/bytebite-code-provider/)
  assert.equal(answerCommands().length, 1)
  const [original] = answerCommands()
  assert.ok(original)
  await choose(/^Retry original answer$/)
  assert.deepEqual(
    answerCommands(),
    [original, original],
    'only the original command and its exact answers are retried'
  )
  assert.equal(original.sessionId, child.id)
  assert.equal(original.requestId, 'child-question')
  assert.match(
    ui.container.textContent!,
    /That Request was answered already/,
    'the refusal shows in the parent, where the answer was given'
  )
  assert.equal(button(/bytebite-code-provider/).disabled, false, 'a definite refusal releases the draft')
  await choose(/bytebite-code-provider/)
  await choose(/^Submit$/)
  const edited = answerCommands()[2]
  assert.ok(edited)
  assert.notEqual(edited.commandId, original.commandId)
  assert.deepEqual(edited.answers, [{ questionId: 'crate', optionIds: ['provider'], text: '' }])
})

test("what a parent's agent received from its delegated child shows as the child's lines in the work", async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const parent = engine.addSession('parent', {
    status: 'working',
    summary: { title: 'Queue work', workspace: '/projects/queue', provider: 'Codex' }
  })
  const child = engine.addSession('child', {
    summary: {
      title: 'Review',
      workspace: '/projects/queue',
      provider: 'Claude',
      providerInstance: 'claude',
      createdBySessionId: parent.id,
      delegatedBy: { parentSessionId: parent.id, taskId: 'task-1' }
    }
  })
  const turn = engine.latestTurn(parent.id)!
  const notice = (id: string, position: number, text: string, patch: Partial<HistoryItem>) =>
    historyItem(parent.id, turn.id, id, position, { kind: 'notice', text: textValue(id, text), ...patch })
  engine.items.set(turn.id, [
    historyItem(parent.id, turn.id, 'entry', 1, {
      kind: 'subagent',
      subagent: {
        origin: 'delegated',
        taskId: 'task-1',
        childSessionId: child.id,
        providerInstance: 'claude',
        provider: 'Claude',
        state: 'completed',
        title: 'Review',
        background: false,
        startedAtMs: Date.now() - 60_000,
        endedAtMs: Date.now(),
        unreported: []
      }
    }),
    notice('asked', 2, 'Review asked for approval', {
      senderSessionId: child.id,
      childRequest: { taskTitle: 'Review', kind: 'approval' }
    }),
    notice('report', 3, 'Steering applied\n\nHalfway: pause.rs is clean.', { senderSessionId: child.id }),
    notice('lost', 4, 'Steering was refused\n\nNearly done.', { senderSessionId: child.id }),
    notice('elsewhere', 5, 'Steering applied\n\nFrom another Session.', { senderSessionId: 'elsewhere' }),
    notice('pushed', 6, 'Delegated task ended: Review', { delegatedTaskIds: ['task-1'] })
  ])
  engine.changeTurn({ ...turn, itemCount: 7, noticeCount: 5 })
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(parent.id)
    for (let step = 0; step < 4; step++) await settle()
  })

  const lines = [...ui.container.querySelectorAll('[data-slot="turn-work"] [data-slot="child-work-end-line"]')].map(
    (line) => line.textContent
  )
  assert.equal(lines.length, 3, lines.join(' | '))
  assert.match(lines[0]!, /Review reported: Halfway: pause\.rs is clean\.$/, 'a report is one line of the child')
  assert.match(lines[1]!, /Review report not delivered: Nearly done\.$/, 'a refused report says so')
  assert.match(lines[2]!, /Review finished/, "a pushed result is the child's end line where it was received")
  const text = ui.container.textContent!
  assert.doesNotMatch(text, /Delegated task ended/, 'the pushed result leaves no plain notice')
  assert.doesNotMatch(text, /asked for approval/, 'a pushed Request leaves no line of its own')
  const bubbles = [...ui.container.querySelectorAll('[data-steer-status]')].map((bubble) => bubble.textContent)
  assert.equal(bubbles.length, 1, "only another Session's steer reads as a message")
  assert.match(bubbles[0]!, /From another Session\./)
})

test('children delegated one after another share one header, their delegate calls standing behind their lines', async (t) => {
  const ui = await renderApp(t)
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine({})
  const parent = engine.addSession('parent', {
    status: 'working',
    summary: { title: 'Release review', workspace: '/projects/queue', provider: 'Claude' }
  })
  const turn = engine.latestTurn(parent.id)!
  // The parent's agent calls `delegate` once per child, so each child's line follows its call.
  const delegateCall = (id: string, position: number, status: 'succeeded' | 'failed', output: string) =>
    historyItem(parent.id, turn.id, id, position, {
      kind: 'tool',
      work: {
        title: textValue(`${id}-title`, 'mcp__bytebite-code__delegate'),
        status,
        output: textValue(`${id}-output`, output),
        outputDroppedBytes: 0,
        changeCount: 0,
        action: { kind: 'mcp', target: 'bytebite-code.delegate' }
      }
    })
  const child = (id: string, position: number, taskId: string, title: string) =>
    historyItem(parent.id, turn.id, id, position, {
      kind: 'subagent',
      subagent: {
        origin: 'delegated',
        taskId,
        childSessionId: `${id}-session`,
        providerInstance: 'default',
        provider: 'Codex',
        state: 'running',
        title,
        background: false,
        startedAtMs: Date.now() - 60_000,
        unreported: []
      }
    })
  const started = (taskId: string) =>
    JSON.stringify({ provider: 'Codex', session_id: `${taskId}-session`, task_id: taskId, turn_id: 'turn' })
  const longCall = delegateCall('call-b', 4, 'succeeded', '{"task":{"result":"' + 'x'.repeat(493))
  longCall.work!.delegatedTaskId = 'task-b'
  longCall.work!.output = { ...longCall.work!.output, complete: false, byteLength: '8000' }
  const unrelated = delegateCall('call-d', 1, 'succeeded', started('task-a'))
  unrelated.work!.title = textValue('call-d-title', 'mcp__other__delegate')
  unrelated.work!.action = { kind: 'mcp', target: 'other.delegate' }
  engine.items.set(turn.id, [
    unrelated,
    delegateCall('call-a', 2, 'succeeded', started('task-a')),
    child('child-a', 3, 'task-a', 'Engine review'),
    longCall,
    child('child-b', 5, 'task-b', 'UI review'),
    delegateCall('call-c', 6, 'failed', 'No such provider instance')
  ])
  engine.changeTurn({ ...turn, itemCount: 7 })
  const app = await openRealController(engine)
  t.after(() => app.close())
  await ui.render(<SessionScreen controller={app.controller} />)
  await ui.act(async () => {
    await app.controller.select(parent.id)
    for (let step = 0; step < 4; step++) await settle()
  })

  const work = ui.container.querySelector('[data-slot="turn-work"]')!
  const groups = work.querySelectorAll('[data-slot="child-work-group"]')
  assert.equal(groups.length, 1, 'the delegated children share one header')
  assert.match(groups[0]!.textContent!, /2 subagents/)
  assert.equal(work.querySelectorAll('[data-slot="child-work-row"]').length, 2, 'each child keeps its own line')
  const calls = [...work.querySelectorAll('[data-item-id]')].map((call) => call.getAttribute('data-item-id'))
  assert.deepEqual(calls, ['call-d', 'call-c'], 'failed and unrelated tools keep their rows')

  // Keep the detail open while the same Session receives another task.
  const click = (target: Element) =>
    ui.act(async () => {
      ;(target as HTMLElement).click()
      await settle()
    })
  await click(work.querySelector('[data-child-id="child-a"] button')!)
  const original = engine.items.get(turn.id)![2]!
  const finished = { ...original, completed: true, subagent: { ...original.subagent!, state: 'completed' as const } }
  const follow = child('follow', 7, 'task-follow', 'Engine review')
  follow.subagent!.childSessionId = original.subagent!.childSessionId
  follow.subagent!.brief = 'Check the revised patch'
  await ui.act(async () => {
    const items = engine.items.get(turn.id)!
    items[2] = finished
    items.push(follow)
    for (const item of [finished, follow]) engine.emit({ kind: 'itemChanged', sessionId: parent.id, item })
    await settle()
  })
  const ids = (selector: string) =>
    [...ui.container.querySelectorAll(selector)].map((row) => row.getAttribute('data-child-id'))
  assert.deepEqual(
    ids('[data-slot="turn-work"] [data-slot="child-work-row"]'),
    ['child-a', 'child-b', 'follow'],
    'the earlier task keeps its line'
  )
  const panel = ui.container.querySelector('[data-slot="child-work-panel"]')!
  assert.match(panel.textContent!, /Check the revised patch/)
  await click(panel.querySelector('[aria-label="Back to subagents"]')!)
  assert.deepEqual(ids('[data-slot="subagents-panel"] button[data-child-id]'), ['child-b', 'follow'])
})
