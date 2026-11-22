import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryItem, HistoryPage, HistoryTextValue, TurnOverview } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A streamed fragment re-renders only its own row (GEN-170), at most once per animation
 * frame (GEN-176). Renders are read from React's commits through the DevTools hook, so the
 * test names components, not how they subscribe.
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
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  // Animation frames run only when the test says a frame has passed.
  let frames = new Map<number, FrameRequestCallback>()
  let nextFrame = 0
  const requestAnimationFrame = (callback: FrameRequestCallback) => {
    frames.set(++nextFrame, callback)
    return nextFrame
  }
  const cancelAnimationFrame = (id: number) => frames.delete(id)
  const runFrame = () => {
    const due = frames
    frames = new Map()
    for (const callback of due.values()) callback(0)
  }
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
    ['requestAnimationFrame', requestAnimationFrame],
    ['cancelAnimationFrame', cancelAnimationFrame],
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
              <HistoryWork history={history} turn={turn} active />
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

    const append = (index: number, fragment: string) =>
      history.event(10 + index, {
        kind: 'contentAppended',
        sessionId: 'session',
        itemId: target,
        field: 'text',
        previousRevision: String(index),
        value: text(`${target}:text`, (streamed += fragment), String(index + 1)),
        fragment,
        trimStartBytes: 0,
        outputDroppedBytes: null
      })
    const own = () => renders.filter((entry) => entry.name === 'HistoryMessage' && entry.itemId === target).length

    renders = []
    let streamed = `answer ${ROWS - 1}`
    const fragments = 12
    for (let index = 0; index < fragments; index++) {
      await React.act(async () => {
        append(index, ` part ${index}`)
        runFrame()
      })
    }
    assert.ok(row().endsWith(` part ${fragments - 1}`), `the streamed row shows its latest text: ${row()}`)
    const collection = renders.filter((entry) => ['HistoryCollection', 'WorkRows', 'HistoryWork'].includes(entry.name))
    assert.deepEqual(collection, [], 'the Turn collection does not render for a fragment')
    const siblings = renders.filter((entry) => entry.itemId && entry.itemId !== target)
    assert.deepEqual(siblings, [], 'no sibling row renders for a fragment')
    assert.equal(own(), fragments, 'with a frame between fragments, the message renders once per fragment')

    // Many fragments within one frame render once, with the latest text.
    renders = []
    await React.act(async () => {
      for (let index = fragments; index < fragments * 2; index++) append(index, ` burst ${index}`)
    })
    assert.equal(own(), 0, 'fragments wait for the next frame')
    await React.act(async () => runFrame())
    assert.equal(own(), 1, 'fragments within one frame render the message once')
    assert.ok(row().endsWith(` burst ${fragments * 2 - 1}`), `the frame shows the latest text: ${row()}`)

    // A window that draws no frames (hidden or covered) still shows streamed text, a little later.
    renders = []
    await React.act(async () => {
      append(fragments * 2, ' unseen')
    })
    assert.equal(own(), 0, 'a fragment first waits for a frame')
    await React.act(() => new Promise((resolve) => setTimeout(resolve, 150)))
    assert.equal(own(), 1, 'without frames the fragment renders after a short wait')
    assert.ok(row().endsWith(' unseen'), `the wait shows the latest text: ${row()}`)
    renders = []
    await React.act(async () => runFrame())
    assert.equal(own(), 0, 'the frame requested with it was dropped')

    // A hidden window renders each fragment at once: it draws no frames and slows its timers.
    renders = []
    Object.defineProperty(window.document, 'hidden', { configurable: true, value: true })
    await React.act(async () => {
      append(fragments * 2 + 1, ' hidden')
    })
    Reflect.deleteProperty(window.document, 'hidden')
    assert.equal(own(), 1, 'a hidden window renders the fragment without waiting')
    assert.ok(row().endsWith(' hidden'), `the hidden window shows the latest text: ${row()}`)

    // A fragment still waiting for its frame does not delay the completed message.
    renders = []
    await React.act(async () => {
      append(fragments * 2 + 2, ' last')
      history.event(10 + fragments * 2 + 3, {
        kind: 'itemChanged',
        sessionId: 'session',
        item: {
          ...item(ROWS - 1),
          completed: true,
          text: text(`${target}:text`, streamed, String(fragments * 2 + 3))
        }
      })
    })
    assert.ok(own() >= 1, 'the completed message renders without waiting for a frame')
    assert.ok(row().endsWith(' last'), `the completed message shows its final text: ${row()}`)
    renders = []
    await React.act(async () => {
      runFrame()
      await new Promise((resolve) => setTimeout(resolve, 150))
    })
    assert.equal(own(), 0, 'the waiting frame and wait were dropped with the completed render')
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

test('covered streaming crosses inline preview into leased text and shows the complete reply immediately on return', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  let previous = new Set<Fiber>()
  let renders = 0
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
        if (name === 'HistoryMessage') renders++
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
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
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
  const { ReplyCoveredContext } = await import('../src/components/session-timeline/use-paced-text')

  const replyId = 'item-reply'
  const emptyItem: HistoryItem = {
    id: replyId,
    sessionId: 'session',
    turnId: 'turn',
    position: 1,
    kind: 'assistantMessage',
    completed: false,
    createdAtMs: 1,
    text: text(`${replyId}:text`, '', '0'),
    work: null
  }
  const page: HistoryPage<HistoryItem> = {
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: 'turn',
    collectionRevision: null,
    entries: [item(0), emptyItem],
    beforeCursor: 'before:0',
    afterCursor: 'after:2',
    hasOlder: false,
    hasNewer: false
  }
  let backingText = ''
  let backingRevision = '0'
  const encoder = new TextEncoder()
  const reader = {
    async items() {
      await setImmediate()
      return page
    },
    async text(_sessionId: string, textRef: { id: string; revision: string }) {
      const total = String(encoder.encode(backingText).byteLength)
      return {
        epoch: 'epoch',
        sequence: Number(backingRevision) + 10,
        sessionId: 'session',
        textRef,
        startByte: '0',
        endByte: total,
        totalBytes: total,
        text: backingText,
        beforeCursor: null,
        afterCursor: null,
        hasEarlier: false,
        hasLater: false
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
  const renderTree = (covered: boolean) => (
    <ReplyCoveredContext.Provider value={covered}>
      <SessionView
        composer={null}
        timeline={
          <div data-turn-id="turn">
            <HistoryWork history={history} turn={turn} active />
          </div>
        }
      />
    </ReplyCoveredContext.Provider>
  )
  try {
    await React.act(async () => {
      root.render(renderTree(true))
    })
    for (let round = 0; round < 10; round++) await React.act(() => setImmediate())

    const fullReply = Array.from(
      { length: 24 },
      (_, i) => `### Check ${i + 1}\n\n- Keep the **answer** ✓, its timing and position.\n`
    ).join('\n')
    const fragments: string[] = []
    for (let offset = 0; offset < fullReply.length; offset += 15) fragments.push(fullReply.slice(offset, offset + 15))

    renders = 0
    for (let index = 0; index < fragments.length; index++) {
      const fragment = fragments[index]!
      backingText += fragment
      const totalBytes = encoder.encode(backingText).byteLength
      const complete = totalBytes <= 512
      const preview = complete ? backingText : backingText.slice(0, 200)
      backingRevision = String(index + 1)
      await React.act(async () => {
        history.event(10 + index, {
          kind: 'contentAppended',
          sessionId: 'session',
          itemId: replyId,
          field: 'text',
          previousRevision: String(index),
          value: {
            preview,
            complete,
            byteLength: String(totalBytes),
            textRef: { id: `${replyId}:text`, revision: backingRevision }
          },
          fragment,
          trimStartBytes: 0,
          outputDroppedBytes: null
        })
      })
    }
    assert.ok(renders <= 15, `covered streaming throttled row renders (${renders} for ${fragments.length} fragments)`)
    // Uncover synchronously (as clicking Close settings does) and verify the first paint has the complete reply.
    await React.act(async () => {
      root.render(renderTree(false))
    })
    const rendered = container.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')?.textContent
    assert.ok(rendered && rendered.includes('Check 1') && rendered.includes('Check 24'), 'uncover paints full reply')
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
