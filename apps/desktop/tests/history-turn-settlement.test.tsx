import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { HistoryReader } from '../src/app-source/history-reader'
import type { HistoryItem, HistoryItemCollection, HistoryTextValue, TurnOverview } from '../src/generated/contracts'

const text = (id: string, preview: string, revision = '1'): HistoryTextValue => ({
  preview,
  complete: true,
  byteLength: String(Buffer.byteLength(preview)),
  textRef: { id, revision }
})

function item(id: string, position: number, body: string, completed: boolean): HistoryItem {
  return {
    id,
    turnId: 'turn',
    sessionId: 'session',
    position,
    kind: position ? 'assistantMessage' : 'userMessage',
    completed,
    createdAtMs: 10 + position,
    text: text(`${id}:text`, body),
    work: null
  }
}

test('settlement moves the authoritative reply beneath kept content with its body and focus', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  const document = window.document
  document.documentElement.dataset.motion = 'reduced'
  const copied: string[] = []
  Object.defineProperty(window.navigator, 'clipboard', {
    value: {
      async writeText(value: string) {
        copied.push(value)
      }
    }
  })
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
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { PresentationClock } = await import('../src/lib/presentation-clock')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const draft = '[Details](#details)\n\nThe exact result'
  const userMessage = item('user', 0, 'Find the result', true)
  const reply = item('reply', 1, draft, false)
  const later = item('later', 2, 'Later unfinished work', false)
  const empty = item('empty', 3, '', false)
  const entries = [userMessage, reply, later, empty]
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
    noticeCount: 0,
    planCount: 0,
    hasUnfinishedContent: false,
    hasUnfinishedMessageContent: false
  }
  let reads = 0
  const reader = {
    async items(_: string, __: string, collection: HistoryItemCollection) {
      reads++
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId: 'session',
        parentId: 'turn',
        collectionRevision: null,
        entries: collection === 'notices' ? entries.filter((row) => row.kind === 'notice') : entries,
        beforeCursor: null,
        afterCursor: null,
        hasOlder: false,
        hasNewer: false
      }
    }
  } as unknown as HistoryReader
  const newHistory = (epoch = 'epoch') =>
    new SessionHistoryState(
      reader,
      epoch,
      'session',
      new HistoryCacheBudget(),
      new HistoryReadPool(),
      () => {},
      () => {},
      (error) => assert.fail(String(error))
    )
  const history = newHistory()
  const resumed = newHistory()
  const replacement = newHistory('new epoch')
  const providerHistory = newHistory()
  const container = document.getElementById('root')!
  const root = createRoot(container)
  const clock = { now: () => 1000, subscribe: () => () => {} }
  const show = async (value: TurnOverview, selected = history) =>
    React.act(async () => {
      root.render(
        <React.StrictMode>
          <TooltipProvider>
            <PresentationClock.Provider value={clock}>
              <HistoryTurn
                history={selected}
                turn={value}
                active={value.status === 'working'}
                modelLabel={(id) => id}
                kept={<div data-kept>Kept content</div>}
              />
            </PresentationClock.Provider>
          </TooltipProvider>
        </React.StrictMode>
      )
    })
  const row = (id: string) => container.querySelector<HTMLElement>(`[data-item-id="${id}"]`)
  const bar = () => container.querySelector<HTMLButtonElement>('button[data-slot="turn-line"]')!
  const markdown = () => row('reply')!.querySelector('[data-slot="chat-markdown"]')!
  try {
    await show(turn)
    const body = markdown()
    const link = body.querySelector<HTMLAnchorElement>('a')!
    const focusOptions: Array<FocusOptions | undefined> = []
    const focus = link.focus.bind(link)
    link.focus = (options) => {
      focusOptions.push(options)
      focus(options)
    }
    focus()
    assert.equal(document.activeElement, link)
    assert.ok(body.closest('[data-history-entry="reply"]'))
    assert.ok(row('later'))
    assert.equal(row('empty'), null)
    assert.equal(container.querySelector('[aria-label="Copy reply"]'), null)

    // The latest visible Item is unfinished. Only the engine's descriptor can choose the answer.
    const finished = `${draft} is café.`
    const settled: TurnOverview = {
      ...turn,
      status: 'completed',
      settledAtMs: 1000,
      finalAssistantMessage: { ...reply, completed: true, text: text('reply:text', finished, '2') }
    }
    await show(settled)
    assert.ok(markdown() === body, 'the settled answer retains the live Markdown node')
    assert.ok(body.querySelector('a') === link, 'the focused link is the same descendant')
    assert.equal(document.activeElement, link)
    assert.deepEqual(focusOptions, [{ preventScroll: true }])
    assert.match(body.textContent!, /The exact result is café\.$/)
    assert.equal(body.closest('[data-history-entry]'), null)
    assert.ok(
      container.querySelector('[data-kept]')!.compareDocumentPosition(body) & window.Node.DOCUMENT_POSITION_FOLLOWING
    )
    assert.equal(row('later'), null)
    assert.equal(row('empty'), null)
    await React.act(async () => container.querySelector<HTMLButtonElement>('[aria-label="Copy reply"]')!.click())
    assert.deepEqual(copied, [finished])

    await React.act(async () => bar().click())
    assert.ok(row('later'))
    assert.equal(row('empty'), null)
    assert.equal(container.querySelectorAll('[data-item-id="reply"]').length, 1)
    assert.ok(markdown() === body)
    await React.act(async () => bar().click())
    assert.equal(row('later'), null)
    assert.ok(markdown() === body)

    const previousReads = reads
    await show(settled, resumed)
    assert.ok(markdown() === body, 'same-Session resynchronization keeps the mounted answer')
    await show({ ...settled, finalAssistantMessage: item('reply', 1, 'Replacement history', true) }, replacement)
    assert.equal(markdown().textContent, 'Replacement history')
    assert.ok(markdown() !== body, 'a new engine epoch with matching IDs mounts its own answer')
    assert.equal(reads, previousReads, 'a cold answer needs no work page')

    const openingNotice: HistoryItem = {
      ...item('task-notice', 0, 'Background task ended: Run checks', true),
      kind: 'notice'
    }
    entries.push(openingNotice, { ...item('other-notice', 4, 'Work detail', true), kind: 'notice' })
    await show({ ...settled, origin: 'provider', userMessage: null, openingNotice, noticeCount: 2 }, providerHistory)
    assert.equal(row('user'), null)
    assert.equal(container.querySelectorAll('[data-item-id="task-notice"]').length, 1)
    assert.equal(row('task-notice')!.textContent, 'Background task ended: Run checks')
    assert.ok(row('task-notice')!.compareDocumentPosition(bar()) & window.Node.DOCUMENT_POSITION_FOLLOWING)
    assert.ok(row('other-notice'))
    assert.ok(markdown())
  } finally {
    await React.act(async () => root.unmount())
    history.close()
    resumed.close()
    replacement.close()
    providerHistory.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
