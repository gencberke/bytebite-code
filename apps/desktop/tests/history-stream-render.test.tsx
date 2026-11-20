import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryItem, HistoryPage, HistoryTextValue, TurnOverview } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A streamed fragment re-renders only its own row (GEN-170). Renders are read from React's
 * commits through the DevTools hook, so the test names components, not how they subscribe.
 */
const ROWS = 40
const target = `item-${ROWS - 1}`

const text = (id: string, preview: string, revision = '0'): HistoryTextValue => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision }
})
function item(position: number): HistoryItem {
  const id = `item-${position}`
  return {
    id,
    sessionId: 'session',
    turnId: 'turn',
    position,
    kind: position ? 'assistantMessage' : 'userMessage',
    completed: id !== target,
    createdAtMs: position,
    text: text(`${id}:text`, position ? `answer ${position}` : 'Start'),
    work: null
  }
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

test('streaming into one message renders that message and nothing around it', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  // Streamed text shows at once instead of being paced over animation frames.
  window.document.documentElement.dataset.motion = 'reduced'
  // A fiber rendered in a commit when it performed work and is not the object the last commit
  // already held (subtrees React skips keep their previous fibers, flags included).
  let previous = new Set<Fiber>()
  let renders: Array<{ name: string; itemId?: string }> = []
  const hook = {
    supportsFiber: true,
    isDisabled: false,
    renderers: new Map(),
    inject: () => 1,
    checkDCE() {},
    onScheduleFiberRoot() {},
    onCommitFiberUnmount() {},
    onPostCommitFiberRoot() {},
    onCommitFiberRoot(_id: number, root: { current: Fiber }) {
      const seen = new Set<Fiber>()
      const stack: Fiber[] = root.current.child ? [root.current.child] : []
      while (stack.length) {
        const fiber = stack.pop()!
        if (fiber.sibling) stack.push(fiber.sibling)
        if (fiber.child) stack.push(fiber.child)
        if (!FUNCTION_TAGS.has(fiber.tag)) continue
        seen.add(fiber)
        if (previous.has(fiber) || !(fiber.flags & PERFORMED_WORK)) continue
        const type = fiber.type as { name?: string; displayName?: string; type?: { name?: string } } | undefined
        const name = type?.displayName ?? type?.name ?? type?.type?.name ?? '?'
        const props = fiber.memoizedProps
        const value = props?.item as HistoryItem | undefined
        renders.push({ name, itemId: value?.id })
      }
      previous = seen
    }
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true],
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', hook]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { HistoryWork } = await import('../src/screens/history-work')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const page: HistoryPage<HistoryItem> = {
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: 'turn',
    collectionRevision: null,
    entries: Array.from({ length: ROWS }, (_, position) => item(position)),
    beforeCursor: 'before:0',
    afterCursor: `after:${ROWS}`,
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
  try {
    await React.act(async () => {
      root.render(
        <SessionView
          composer={null}
          timeline={
            <div data-turn-id="turn">
              <HistoryWork history={history} turn={turn} />
            </div>
          }
        />
      )
    })
    for (let round = 0; round < 10; round++) await React.act(() => setImmediate())
    const row = () => container.querySelector(`[data-item-id="${target}"]`)?.textContent ?? ''
    // The Turn's user message heads the Turn, not its work.
    assert.equal(container.querySelectorAll('[data-item-id]').length, ROWS - 1, 'every resident answer is displayed')
    assert.match(row(), new RegExp(`answer ${ROWS - 1}$`))

    renders = []
    let streamed = `answer ${ROWS - 1}`
    const fragments = 12
    for (let index = 0; index < fragments; index++) {
      const fragment = ` part ${index}`
      streamed += fragment
      await React.act(async () => {
        history.event(10 + index, {
          kind: 'contentAppended',
          sessionId: 'session',
          itemId: target,
          field: 'text',
          previousRevision: String(index),
          value: text(`${target}:text`, streamed, String(index + 1)),
          fragment,
          trimStartBytes: 0,
          outputDroppedBytes: null
        })
      })
    }
    assert.ok(row().endsWith(` part ${fragments - 1}`), `the streamed row shows its latest text: ${row()}`)
    const collection = renders.filter((entry) => ['HistoryCollection', 'WorkRows', 'HistoryWork'].includes(entry.name))
    assert.deepEqual(collection, [], 'the Turn collection does not render for a fragment')
    const siblings = renders.filter((entry) => entry.itemId && entry.itemId !== target)
    assert.deepEqual(siblings, [], 'no sibling row renders for a fragment')
    const own = renders.filter((entry) => entry.name === 'HistoryMessage' && entry.itemId === target)
    assert.equal(own.length, fragments, 'the streamed message renders once per fragment')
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
