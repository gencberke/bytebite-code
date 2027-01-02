import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { HistoryReader } from '../src/app-source/history-reader'
import type { CompactionState, HistoryItem, HistoryItemCollection, HistoryTextValue, TurnOverview } from '../src/generated/contracts'

const text = (id: string, preview: string): HistoryTextValue => ({
  preview,
  complete: true,
  byteLength: String(Buffer.byteLength(preview)),
  textRef: { id, revision: '1' }
})

const item = (id: string, position: number, kind: HistoryItem['kind'], body: string): HistoryItem => ({
  id,
  turnId: 'turn',
  sessionId: 'session',
  position,
  kind,
  completed: true,
  createdAtMs: 10 + position,
  text: text(`${id}:text`, body),
  work: null
})

/** The provider's own compaction inside the Turn, by its state; an unfinished one has no saved words. */
const compaction = (id: string, position: number, state: CompactionState): HistoryItem => ({
  ...item(id, position, 'notice', state === 'running' ? '' : 'Context compacted'),
  completed: state !== 'running',
  inlineCompaction: state
})

test('steering, request receipts and inline compactions stay in order and fold with their Turn', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  const document = window.document
  document.documentElement.dataset.motion = 'reduced'
  const globals = {
    window,
    document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    CustomEvent: window.CustomEvent,
    customElements: window.customElements,
    MutationObserver: window.MutationObserver,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const saved = Object.keys(globals).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { HistoryTurn } = await import('../src/screens/history-turn')
  const { LatestSteer } = await import('../src/screens/steer-mapping')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { PresentationClock } = await import('../src/lib/presentation-clock')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const userMessage = item('user', 0, 'userMessage', 'Fix the build')
  const steer = item('steer', 2, 'notice', 'Steering applied\n\nUse the release profile')
  const notice = item('notice', 3, 'notice', 'Model switched')
  const refused = item('refused', 4, 'notice', 'Steering was refused\n\nStop after the build')
  const entries = [
    userMessage,
    item('work', 1, 'assistantMessage', 'Rebuilding'),
    steer,
    notice,
    refused,
    item('compact', 5, 'notice', 'Context compacted'),
    item('later', 6, 'assistantMessage', 'Running checks'),
    compaction('again', 7, 'running')
  ]
  const turn: TurnOverview = {
    id: 'turn',
    origin: 'user',
    sessionId: 'session',
    position: 0,
    status: 'working',
    startedAtMs: 10,
    settledAtMs: null,
    modelProvider: text('provider', 'provider'),
    modelId: text('model', 'model'),
    modelEffort: null,
    runtimeMode: text('mode', 'mode'),
    error: null,
    userMessage,
    finalAssistantMessage: null,
    itemCount: entries.length,
    requestCount: 5,
    noticeCount: 5,
    planCount: 0,
    hasUnfinishedContent: false,
    hasUnfinishedMessageContent: false
  }
  const page = (entries: unknown[], parentId = 'turn') => ({
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId,
    collectionRevision: null,
    entries,
    beforeCursor: null,
    afterCursor: null,
    hasOlder: false,
    hasNewer: false
  })
  const reader = {
    async requests() {
      return page(
        ['legacy', 'answered', 'waiting', 'orphan', 'approval'].map((id, position) => ({
          id,
          position,
          turnId: 'turn',
          isQuestion: id !== 'approval',
          itemId: id === 'orphan' ? 'evicted' : position ? 'steer' : null,
          title: text(id, id),
          subject: text(id + ':subject', id === 'approval' ? 'cargo test' : ''),
          status: position === 2 ? 'pending' : 'resolved',
          questionCount: id === 'approval' ? 0 : 1,
          hasAnswers: id !== 'approval'
        }))
      )
    },
    async questions(_session: string, id: string) {
      return page(
        [
          {
            id: id + ':answer',
            position: 0,
            prompt: text(id + ':prompt', 'Which profile?'),
            freeText: text(id + ':reply', 'Release'),
            selectionCount: 0,
            skipped: false
          }
        ],
        id
      )
    },
    async items(_session: string, _turn: string, collection: HistoryItemCollection) {
      return page(collection === 'notices' ? entries.filter((entry) => entry.kind === 'notice') : entries)
    }
  } as unknown as HistoryReader
  const history = new SessionHistoryState(
    reader,
    'epoch',
    'session',
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => assert.fail(String(error))
  )
  const container = document.getElementById('root')!
  const root = createRoot(container)
  const clock = { now: () => 1000, subscribe: () => () => {} }
  const show = async (value: TurnOverview) =>
    React.act(async () => {
      root.render(
        <TooltipProvider>
          <PresentationClock.Provider value={clock}>
            <LatestSteer.Provider value={{ itemId: 'refused', reason: 'The Turn ended before the guidance arrived.' }}>
              <HistoryTurn history={history} turn={value} active={value.status === 'working'} modelLabel={(id) => id} />
            </LatestSteer.Provider>
          </PresentationClock.Provider>
        </TooltipProvider>
      )
    })
  const steerRows = () => container.querySelectorAll('[data-item-id="steer"]')
  const order = () =>
    Array.from(
      container.querySelectorAll('[data-slot="turn-work"] :is([data-item-id], [data-question-receipt])'),
      (row) => row.getAttribute('data-item-id') ?? row.getAttribute('data-question-receipt')
    )
  const expected = ['legacy', 'orphan', 'work', 'steer', 'answered', 'refused', 'compact', 'later', 'again']
  try {
    const approval = () => container.querySelector('[data-request-id="approval"]')
    await show(turn)
    assert.match(approval()!.textContent!, /cargo test/)
    assert.deepEqual(order(), expected)
    assert.match(
      container.querySelector('[data-question-receipt="answered"]')!.textContent!,
      /Which profile\?: Release/
    )
    // One saved before the state existed, and one still at work.
    const dividers = () => Array.from(container.querySelectorAll('[data-slot="inline-compaction"]'))
    assert.deepEqual(
      dividers().map((row) => row.textContent),
      ['Context compacted', 'Compacting context']
    )
    const running = container.querySelector('[data-item-id="again"]')
    await React.act(async () =>
      history.event(2, { kind: 'itemChanged', sessionId: 'session', item: compaction('again', 7, 'completed') })
    )
    assert.deepEqual(order(), expected, 'the row keeps its place')
    assert.equal(container.querySelector('[data-item-id="again"]'), running, 'the same row settles')
    assert.equal(dividers()[1]!.textContent, 'Context compacted')
    assert.equal(steerRows().length, 1, 'the guidance appears once')
    const bubble = steerRows()[0]!.querySelector('[data-slot="user-message"]')
    assert.ok(bubble, 'the guidance is a user message')
    assert.equal(bubble.querySelector('[data-slot="chat-markdown"]')!.textContent, 'Use the release profile')
    assert.ok(steerRows()[0]!.closest('[data-slot="turn-work"]'), 'it sits in the Turn work at its position')
    assert.ok(steerRows()[0]!.querySelector('[data-steer-status="applied"]'))
    const refusal = container.querySelector('[data-item-id="refused"] [data-steer-status="rejected"]')
    assert.ok(refusal?.closest('[data-slot="turn-work"]'), 'a refused steer stays in the Turn work')
    assert.match(
      refusal!.textContent ?? '',
      /Not delivered · The Turn ended before the guidance arrived\./,
      'the latest steer says why it was refused where the user reads it'
    )

    await show({ ...turn, status: 'completed', settledAtMs: 1000 })
    assert.equal(approval(), null, 'the approval folds when work finishes')
    assert.doesNotMatch(container.textContent!, /Context compacted|Which profile/)
    assert.equal(steerRows().length, 0, 'it folds with the settled Turn')
    assert.ok(container.querySelector('[data-item-id="notice"]'), 'ordinary notices stay visible')
    await React.act(async () => container.querySelector<HTMLButtonElement>('button[data-slot="turn-line"]')!.click())
    assert.deepEqual(order(), expected)
    assert.match(approval()!.textContent!, /cargo test/)
    assert.equal(steerRows().length, 1, 'expanding the Turn shows it again')
  } finally {
    await React.act(async () => root.unmount())
    history.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
