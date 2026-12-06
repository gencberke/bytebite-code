import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type {
  ApprovalRequest,
  HistoryItem,
  HistoryPage,
  HistoryTextValue,
  Subagent,
  TurnOverview
} from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A provider's own subagents in the parent's Turn (GEN-68): each is one line where it was
 * launched, children launched together share a header, and a child's own Items are its activity
 * under its line, never rows of the parent's work.
 */

const text = (id: string, preview: string): HistoryTextValue => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision: '1' }
})

function row(position: number, fields: Partial<HistoryItem> & Pick<HistoryItem, 'id' | 'kind'>): HistoryItem {
  return {
    sessionId: 'session',
    turnId: 'turn',
    position,
    completed: true,
    createdAtMs: position,
    text: text(`${fields.id}:text`, ''),
    work: null,
    ...fields
  }
}

const subagent = (fields: Partial<Subagent> & Pick<Subagent, 'title' | 'state'>): Subagent => ({
  background: false,
  startedAtMs: Date.now() - 64_000,
  unreported: [],
  ...fields
})

const entries: HistoryItem[] = [
  row(0, { id: 'user', kind: 'userMessage', text: text('user:text', 'Look into the reader') }),
  row(1, {
    id: 'ping',
    kind: 'subagent',
    completed: false,
    subagent: subagent({ title: 'Ping', role: 'Explore', state: 'running', progress: 'Reading reader.rs' })
  }),
  row(2, {
    id: 'pong',
    kind: 'subagent',
    subagent: subagent({ title: 'Pong', state: 'failed', failure: 'Pong crashed.', endedAtMs: 4000 })
  }),
  row(3, {
    id: 'ping-read',
    kind: 'tool',
    childItemId: 'ping',
    work: {
      title: text('ping-read:title', 'Read reader.rs'),
      status: 'succeeded',
      output: text('ping-read:output', ''),
      outputDroppedBytes: 0,
      changeCount: 0
    }
  }),
  row(4, {
    id: 'ping-text',
    kind: 'assistantMessage',
    childItemId: 'ping',
    text: text('ping-text:text', 'The reader stops at line 88.')
  })
]

async function openTurn(waiting: Map<string, 'approval' | 'answer'>, onSelectChild?: (id: string) => void) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  for (const [name, value] of new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ]))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { HistoryWork } = await import('../src/screens/history-work')
  const { ChildWorkContext } = await import('../src/screens/child-work-mapping')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const page: HistoryPage<HistoryItem> = {
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: 'turn',
    collectionRevision: null,
    entries,
    beforeCursor: 'before:0',
    afterCursor: `after:${entries.length}`,
    hasOlder: false,
    hasNewer: false
  }
  const reader = {
    async items() {
      await setImmediate()
      return page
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
    () => {}
  )
  const turn = {
    id: 'turn',
    sessionId: 'session',
    position: 0,
    status: 'working',
    finalAssistantMessage: null
  } as unknown as TurnOverview
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  await React.act(async () => {
    root.render(
      <ChildWorkContext.Provider value={{ waiting, providerName: 'Claude Code', onSelectChild }}>
        <SessionView
          composer={null}
          timeline={
            <div data-turn-id="turn">
              <HistoryWork history={history} turn={turn} active />
            </div>
          }
        />
      </ChildWorkContext.Provider>
    )
  })
  for (let round = 0; round < 20; round++)
    await React.act(async () => {
      await setImmediate()
    })
  return {
    container,
    async click(element: Element) {
      await React.act(async () => {
        ;(element as HTMLElement).click()
        await setImmediate()
      })
    },
    unmount: () => React.act(async () => root.unmount())
  }
}

test("children launched together share one header, stay compact inline, and select into the side panel", async () => {
  const selected: string[] = []
  const view = await openTurn(new Map([['ping', 'approval']]), (id) => selected.push(id))
  const { container } = view
  const group = container.querySelector('[data-slot="child-work-group"]')
  assert.ok(group, 'two adjacent children are one group')
  assert.match(group.textContent ?? '', /2 subagents/)
  assert.match(group.textContent ?? '', /1 awaiting approval/, 'a child with a pending Request waits')
  assert.equal(container.querySelectorAll('[data-slot="child-work-row"]').length, 2)
  assert.equal(
    container.querySelector('[data-slot="tool-run"]'),
    null,
    "a child's tool call is not a row of the parent's work"
  )
  assert.doesNotMatch(container.textContent ?? '', /line 88/, "a child's text never joins the parent's work")

  const ping = container.querySelector('[data-child-id="ping"]')!
  assert.match(ping.textContent ?? '', /awaiting approval/)
  assert.equal(ping.querySelector('button[aria-expanded]'), null, 'compact row never expands inline (GEN-308)')
  await view.click(ping.querySelector('button')!)
  assert.deepEqual(selected, ['ping'], 'clicking a subagent row selects it for the right side panel')
  assert.doesNotMatch(ping.textContent ?? '', /line 88/, 'clicking does not expand brief/activity inline')
  const pong = container.querySelector('[data-child-id="pong"]')!
  assert.match(pong.textContent ?? '', /failed/)
  await view.unmount()
})

test("a child's Request card names the child", async () => {
  const { approvalView, awaitingTitle } = await import('../src/screens/request-mapping')
  const request = {
    title: 'Run this command?',
    subject: 'cargo test',
    childItemId: 'ping',
    childTitle: 'Ping'
  } as unknown as ApprovalRequest
  assert.equal(approvalView({ ...request, options: [] } as ApprovalRequest).title, 'Ping: Run this command?')
  assert.equal(awaitingTitle(request), 'Ping: Run this command? cargo test')
  const parent = { ...request, childItemId: undefined, childTitle: undefined } as ApprovalRequest
  assert.equal(awaitingTitle(parent), 'Run this command? cargo test')
})
