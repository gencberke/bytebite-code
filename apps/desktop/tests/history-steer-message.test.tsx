import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { HistoryReader } from '../src/app-source/history-reader'
import type { HistoryItem, HistoryItemCollection, HistoryTextValue, TurnOverview } from '../src/generated/contracts'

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

test('steering guidance reads as a user message inside its Turn and folds with the Turn', async () => {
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
  const entries = [userMessage, item('work', 1, 'assistantMessage', 'Rebuilding'), steer, notice, refused]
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
    requestCount: 0,
    noticeCount: 3,
    planCount: 0,
    hasUnfinishedContent: false,
    hasUnfinishedMessageContent: false
  }
  const reader = {
    async items(_session: string, _turn: string, collection: HistoryItemCollection) {
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId: 'session',
        parentId: 'turn',
        collectionRevision: null,
        entries: collection === 'notices' ? entries.filter((entry) => entry.kind === 'notice') : entries,
        beforeCursor: null,
        afterCursor: null,
        hasOlder: false,
        hasNewer: false
      }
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
  try {
    await show(turn)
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
    assert.equal(steerRows().length, 0, 'it folds with the settled Turn')
    assert.ok(container.querySelector('[data-item-id="notice"]'), 'ordinary notices stay visible')
    await React.act(async () => container.querySelector<HTMLButtonElement>('button[data-slot="turn-line"]')!.click())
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
