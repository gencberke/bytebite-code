import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import React from 'react'
import type {
  HistoryItem,
  HistoryPage,
  HistoryTextChunk,
  HistoryTextValue,
  TurnOverview
} from '../src/generated/contracts'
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

// React keeps the first DevTools hook it sees. Route each commit to the mounted test.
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

async function openHistory(
  entries = Array.from({ length: ROWS }, (_, position) => item(position)),
  readText?: HistoryReader['text']
) {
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
      const name = type?.displayName ?? type?.name ?? type?.type?.name ?? '?'
      const props = fiber.memoizedProps
      const value = props?.item as HistoryItem | undefined
      renders.push({ name, itemId: value?.id })
    }
    previous = seen
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['CustomEvent', window.CustomEvent],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['requestAnimationFrame', requestAnimationFrame],
    ['cancelAnimationFrame', cancelAnimationFrame],
    ['IS_REACT_ACT_ENVIRONMENT', true],
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', renderHook]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { HistoryWork } = await import('../src/screens/history-work')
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
    },
    text: readText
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
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  return {
    act: React.act,
    window,
    root,
    container,
    history,
    runFrame,
    renders: () => renders,
    clearRenders: () => {
      renders = []
    },
    async close() {
      await React.act(async () => root.unmount())
      history.close()
      recordCommit = undefined
      for (const [name, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    },
    async render(work: React.ReactNode) {
      await React.act(async () => {
        root.render(
          <TooltipProvider>
            <SessionView composer={null} timeline={work} />
          </TooltipProvider>
        )
      })
      for (let round = 0; round < 10; round++) await React.act(() => setImmediate())
    },
    HistoryWork
  }
}

test('streaming into one message renders that message and nothing around it', async () => {
  const view = await openHistory()
  const { act, window, container, history, runFrame, clearRenders, HistoryWork } = view
  const turn = {
    id: 'turn',
    sessionId: 'session',
    position: 0,
    status: 'working',
    finalAssistantMessage: null
  } as unknown as TurnOverview
  try {
    await view.render(
      <div data-turn-id="turn">
        <HistoryWork history={history} turn={turn} active />
      </div>
    )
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
    const own = () =>
      view.renders().filter((entry) => entry.name === 'HistoryMessage' && entry.itemId === target).length

    // A structural update to another row must not make this row's next
    // streamed fragment bypass its frame.
    await act(async () => {
      const sibling = item(1)
      history.event(9, {
        kind: 'itemChanged',
        sessionId: 'session',
        item: { ...sibling, text: text(sibling.text.textRef.id, 'Updated answer', '1') }
      })
    })
    clearRenders()
    let streamed = `answer ${ROWS - 1}`
    const fragments = 12
    await act(async () => append(0, ' part 0'))
    assert.equal(own(), 0, 'a sibling update does not make the next fragment render early')
    await act(async () => runFrame())
    for (let index = 1; index < fragments; index++) {
      await act(async () => {
        append(index, ` part ${index}`)
        runFrame()
      })
    }
    assert.ok(row().endsWith(` part ${fragments - 1}`), `the streamed row shows its latest text: ${row()}`)
    const collection = view
      .renders()
      .filter((entry) => ['HistoryCollection', 'WorkRows', 'HistoryWork'].includes(entry.name))
    assert.deepEqual(collection, [], 'the Turn collection does not render for a fragment')
    const siblings = view.renders().filter((entry) => entry.itemId && entry.itemId !== target)
    assert.deepEqual(siblings, [], 'no sibling row renders for a fragment')
    assert.equal(own(), fragments, 'with a frame between fragments, the message renders once per fragment')

    // Many fragments within one frame render once, with the latest text.
    clearRenders()
    await act(async () => {
      for (let index = fragments; index < fragments * 2; index++) append(index, ` burst ${index}`)
    })
    assert.equal(own(), 0, 'fragments wait for the next frame')
    await act(async () => runFrame())
    assert.equal(own(), 1, 'fragments within one frame render the message once')
    assert.ok(row().endsWith(` burst ${fragments * 2 - 1}`), `the frame shows the latest text: ${row()}`)

    // A window that draws no frames (hidden or covered) still shows streamed text, a little later.
    clearRenders()
    await act(async () => {
      append(fragments * 2, ' unseen')
    })
    assert.equal(own(), 0, 'a fragment first waits for a frame')
    await act(() => new Promise((resolve) => setTimeout(resolve, 150)))
    assert.equal(own(), 1, 'without frames the fragment renders after a short wait')
    assert.ok(row().endsWith(' unseen'), `the wait shows the latest text: ${row()}`)
    clearRenders()
    await act(async () => runFrame())
    assert.equal(own(), 0, 'the frame requested with it was dropped')

    // A hidden window renders each fragment at once: it draws no frames and slows its timers.
    clearRenders()
    Object.defineProperty(window.document, 'hidden', { configurable: true, value: true })
    await act(async () => {
      append(fragments * 2 + 1, ' hidden')
    })
    Reflect.deleteProperty(window.document, 'hidden')
    assert.equal(own(), 1, 'a hidden window renders the fragment without waiting')
    assert.ok(row().endsWith(' hidden'), `the hidden window shows the latest text: ${row()}`)

    // A fragment still waiting for its frame does not delay the completed message.
    clearRenders()
    await act(async () => {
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
    clearRenders()
    await act(async () => {
      runFrame()
      await new Promise((resolve) => setTimeout(resolve, 150))
    })
    assert.equal(own(), 0, 'the waiting frame and wait were dropped with the completed render')
  } finally {
    await view.close()
  }
})

test('a mounted reply keeps streaming when its body outgrows the inline preview during pending reads', async () => {
  const reply = item(ROWS - 1)
  const id = reply.text.textRef.id
  let body = reply.text.preview
  const reads: Array<() => void> = []
  const view = await openHistory([item(0), reply], async (_sessionId, textRef) => {
    const current = body
    const end = String(current.length)
    await new Promise<void>((resolve) => reads.push(resolve))
    return {
      epoch: 'epoch',
      sequence: Number(textRef.revision) + 9,
      sessionId: 'session',
      textRef,
      startByte: '0',
      endByte: end,
      totalBytes: end,
      text: current,
      beforeCursor: null,
      afterCursor: null,
      hasEarlier: false,
      hasLater: false
    }
  })
  const { act, history, runFrame, HistoryWork } = view
  const turn = {
    id: 'turn',
    sessionId: 'session',
    position: 0,
    status: 'working',
    finalAssistantMessage: null
  } as unknown as TurnOverview
  try {
    await view.render(
      <div data-turn-id="turn">
        <HistoryWork history={history} turn={turn} active />
      </div>
    )
    const shown = () =>
      view.container.querySelector(`[data-item-id="${target}"] [data-slot="chat-markdown"]`)?.textContent
    assert.equal(shown(), body)
    let revision = 0
    for (let frame = 0; frame < 4; frame++) {
      await act(async () => {
        for (let index = 0; index < 10; index++) {
          const fragment = (' ' + String(revision).padStart(2, '0')).repeat(21) + '.'
          body += fragment
          history.event(10 + revision, {
            kind: 'contentAppended',
            sessionId: 'session',
            itemId: target,
            field: 'text',
            previousRevision: String(revision),
            value: {
              preview: body.slice(0, 512),
              complete: body.length <= 512,
              byteLength: String(body.length),
              textRef: { id, revision: String(++revision) }
            },
            fragment,
            trimStartBytes: 0,
            outputDroppedBytes: null
          })
        }
        runFrame()
      })
    }
    assert.equal(shown(), body, 'the working reply shows every fragment while text transport is still blocked')
    assert.equal(reads.length, 0, 'the exact mounted prefix and its appends need no text read')
  } finally {
    await view.close()
    reads.splice(0).forEach((resolve) => resolve())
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
      const name = type?.displayName ?? type?.name ?? type?.type?.name ?? '?'
      if (name === 'HistoryMessage') renders++
    }
    previous = seen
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
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', renderHook]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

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
    recordCommit = undefined
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})

test('opening paged live output finishes even when every response trails a new fragment', async () => {
  const id = 'busy-command'
  let body = ('x'.repeat(79) + '\n').repeat(900)
  let revision = 0
  const output = () => ({
    ...text(id + ':output', body.slice(0, 512), String(revision)),
    complete: false,
    byteLength: String(Buffer.byteLength(body))
  })
  const command: HistoryItem = {
    ...item(1),
    id,
    kind: 'commandExecution',
    completed: false,
    text: text(id + ':text', ''),
    work: {
      title: text(id + ':title', 'script'),
      status: 'running',
      output: output(),
      outputDroppedBytes: 0,
      changeCount: 0
    }
  }
  const reads: { start: number; release(): void }[] = []
  const view = await openHistory([item(0), command], async (sessionId, textRef, request) => {
    const bytes = Buffer.from(body)
    const start = 'byteOffset' in request ? Number(request.byteOffset) : 0
    const end = Math.min(start + 65536, bytes.length)
    const sequence = revision + 1
    await new Promise<void>((release) => reads.push({ start, release }))
    return {
      epoch: 'epoch',
      sessionId,
      textRef,
      sequence,
      startByte: String(start),
      endByte: String(end),
      totalBytes: String(bytes.length),
      text: bytes.subarray(start, end).toString(),
      beforeCursor: null,
      afterCursor: null,
      hasEarlier: start > 0,
      hasLater: end < bytes.length
    }
  })
  const { act, window, container, history, runFrame, HistoryWork } = view
  const { TimelineDetailContext } = await import('../src/components/session-timeline/timeline-detail')
  const turn = { id: 'turn', sessionId: 'session', status: 'working' } as TurnOverview
  let copied: string | undefined
  Object.defineProperty(window.navigator, 'clipboard', {
    value: {
      async writeText(text: string) {
        copied = text
      }
    }
  })
  const copy = () => container.querySelector<HTMLButtonElement>('button[aria-label="Copy output"]')
  try {
    await view.render(
      <TimelineDetailContext.Provider value={{ reasoning: 'folded', toolCalls: 'open', commandOutput: 'open' }}>
        <HistoryWork history={history} turn={turn} active />
      </TimelineDetailContext.Provider>
    )
    for (const [index, fragment] of ['first ✓\n', 'second 🙂  '].entries()) {
      assert.equal(reads.length, index + 1)
      assert.ok(!copy() || copy()!.disabled, 'partial output cannot be copied')
      await act(async () => {
        body += fragment
        const previousRevision = String(revision++)
        history.event(1 + revision, {
          kind: 'contentAppended',
          sessionId: 'session',
          itemId: id,
          field: 'output',
          previousRevision,
          value: output(),
          fragment,
          trimStartBytes: 0,
          outputDroppedBytes: 0
        })
        runFrame()
      })
      await act(async () => {
        reads[index]!.release()
        await setImmediate()
      })
    }
    await act(async () => runFrame())
    assert.deepEqual(
      reads.map(({ start }) => start),
      [512, 512 + 65536]
    )
    assert.ok(copy() && !copy()!.disabled)
    await act(async () => copy()!.click())
    assert.ok(copied === body, 'Copy joins both pages and both live fragments exactly once')
  } finally {
    await view.close()
  }
})

test('open command output crosses the inline limit on the next frame without reading history', async (t) => {
  const id = 'live-command'
  const textId = `${id}:output`
  let body = 'x'.repeat(399) + '\n'
  let revision = 0
  const descriptor = (): HistoryTextValue => {
    const byteLength = Buffer.byteLength(body)
    return {
      ...text(textId, body.slice(0, 512), String(revision)),
      complete: byteLength <= 512,
      byteLength: String(byteLength)
    }
  }
  const command: HistoryItem = {
    ...item(1),
    id,
    kind: 'commandExecution',
    completed: false,
    text: text(`${id}:text`, ''),
    work: {
      title: text(`${id}:title`, 'script'),
      status: 'running',
      output: descriptor(),
      outputDroppedBytes: 0,
      changeCount: 0
    }
  }
  const reads: string[] = []
  const view = await openHistory([item(0), command], async (_sessionId, textRef) => {
    reads.push(textRef.id)
    throw new Error('The inline output and append already cover this revision')
  })
  const { act, window, container, history, runFrame, HistoryWork } = view
  const { TimelineDetailContext } = await import('../src/components/session-timeline/timeline-detail')
  const turn = { id: 'turn', sessionId: 'session', status: 'working' } as TurnOverview
  let copied: string | undefined
  Object.defineProperty(window.navigator, 'clipboard', {
    value: {
      async writeText(value: string) {
        copied = value
      }
    }
  })
  const shown = () => container.querySelector(`[data-item-id="${id}"] pre.max-h-64`)?.textContent
  const append = (fragment: string) => {
    body += fragment
    const previousRevision = String(revision++)
    history.event(1 + revision, {
      kind: 'contentAppended',
      sessionId: 'session',
      itemId: id,
      field: 'output',
      previousRevision,
      value: descriptor(),
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: 0
    })
  }
  try {
    await view.render(
      <TimelineDetailContext.Provider value={{ reasoning: 'folded', toolCalls: 'open', commandOutput: 'open' }}>
        <HistoryWork history={history} turn={turn} active />
      </TimelineDetailContext.Provider>
    )
    assert.equal(shown(), body, 'the initial 400 bytes show inline')
    assert.deepEqual(reads, [])
    t.mock.timers.enable({ apis: ['setTimeout'] })
    await act(async () => append('y'.repeat(199) + '\n'))
    await act(async () => runFrame())
    assert.deepEqual(reads, [], 'the exact inline prefix and new bytes need no history read')
    assert.equal(shown(), body, 'the first frame after crossing the limit has all 600 bytes')

    await act(async () => append('A later Unicode line ✓\n'))
    await act(async () => append('final spaces  '))
    await act(async () => runFrame())
    assert.equal(shown(), body, 'the next frame includes both later fragments')
    const copy = container.querySelector<HTMLButtonElement>(`[data-item-id="${id}"] button[aria-label="Copy output"]`)
    assert.ok(copy && !copy.disabled, 'Copy remains available while the command is running')
    await act(async () => copy.click())
    assert.equal(copied, body, 'Copy includes the complete current body and trailing spaces')
    assert.deepEqual(reads, [])
  } finally {
    await view.close()
  }
})

for (const kind of ['reply', 'command output'] as const) {
  test(`a hydrated ${kind} renders at most once per frame and copies the settled body`, async (t) => {
    const isReply = kind === 'reply'
    const id = 'streamed'
    const field = isReply ? 'text' : 'output'
    const textId = `${id}:${field}`
    let body = 'An initial line with **literal** Markdown and ✓.\n'.repeat(24)
    let revision = 0
    const encoder = new TextEncoder()
    const descriptor = (): HistoryTextValue => ({
      preview: body.slice(0, 200),
      complete: false,
      byteLength: String(encoder.encode(body).byteLength),
      textRef: { id: textId, revision: String(revision) }
    })
    const user = item(0)
    const stream: HistoryItem = {
      ...item(1),
      id,
      kind: isReply ? 'assistantMessage' : 'commandExecution',
      completed: false,
      text: isReply ? descriptor() : text(`${id}:text`, ''),
      work: isReply
        ? null
        : {
            title: text(`${id}:title`, 'pnpm check'),
            status: 'running',
            output: descriptor(),
            outputDroppedBytes: 0,
            changeCount: 0
          }
    }
    const view = await openHistory([user, stream], async (_session, textRef): Promise<HistoryTextChunk> => {
      assert.deepEqual(textRef, descriptor().textRef)
      const total = descriptor().byteLength
      return {
        epoch: 'epoch',
        sequence: 1 + revision,
        sessionId: 'session',
        textRef,
        startByte: '0',
        endByte: total,
        totalBytes: total,
        text: body,
        beforeCursor: null,
        afterCursor: null,
        hasEarlier: false,
        hasLater: false
      }
    })
    const { act, window, container, history, runFrame } = view
    const { HistoryTurn } = await import('../src/screens/history-turn')
    const { TimelineDetailContext } = await import('../src/components/session-timeline/timeline-detail')
    let copied: string | undefined
    Object.defineProperty(window.navigator, 'clipboard', {
      value: {
        async writeText(value: string) {
          copied = value
        }
      }
    })
    const turn = {
      id: 'turn',
      sessionId: 'session',
      position: 0,
      status: 'working',
      startedAtMs: 1,
      settledAtMs: null,
      userMessage: user,
      modelId: text('model', 'Codex'),
      itemCount: 2,
      noticeCount: 0,
      finalAssistantMessage: null
    } as unknown as TurnOverview
    const render = (next: TurnOverview) =>
      view.render(
        <TimelineDetailContext.Provider value={{ reasoning: 'folded', toolCalls: 'open', commandOutput: 'open' }}>
          <HistoryTurn history={history} turn={next} active={next.status === 'working'} modelLabel={(id) => id} />
        </TimelineDetailContext.Provider>
      )
    const visible = () =>
      container.querySelector(
        isReply
          ? '[data-slot="assistant-message"] [data-slot="chat-markdown"]'
          : '[data-item-id="streamed"] pre:last-child'
      )?.textContent
    try {
      await render(turn)
      assert.match(visible() ?? '', /Markdown and ✓/, 'the incomplete preview has been hydrated')
      assert.equal(visible()?.match(/Markdown and ✓/g)?.length, 24, 'the body includes lines outside the preview')
      const bodyRenders = () =>
        view.renders().filter(({ name }) => name === (isReply ? 'AssistantMessage' : 'ToolDetailContent')).length
      view.clearRenders()
      t.mock.timers.enable({ apis: ['setTimeout'] })
      // Separate commits model separately delivered engine events before the next paint.
      for (const fragment of ['\nFirst signed ✓', '\nSecond', '\nFinal tail  ']) {
        await act(async () => {
          body += fragment
          const previousRevision = String(revision++)
          history.event(1 + revision, {
            kind: 'contentAppended',
            sessionId: 'session',
            itemId: id,
            field,
            previousRevision,
            value: descriptor(),
            fragment,
            trimStartBytes: 0,
            outputDroppedBytes: isReply ? null : 0
          })
        })
      }
      const beforeFrame = bodyRenders()
      await act(async () => runFrame())
      const throughFrame = bodyRenders()
      assert.match(visible() ?? '', /Final tail\s*$/, 'the next frame includes the exact last fragment')

      const settled: HistoryItem = {
        ...stream,
        completed: true,
        text: isReply ? descriptor() : stream.text,
        work: stream.work && { ...stream.work, status: 'succeeded', output: descriptor() }
      }
      await act(async () => history.event(2 + revision, { kind: 'itemChanged', sessionId: 'session', item: settled }))
      if (isReply) {
        await render({ ...turn, status: 'completed', settledAtMs: 2, finalAssistantMessage: settled })
      }
      const copy = container.querySelector<HTMLButtonElement>(
        `button[aria-label="Copy ${isReply ? 'reply' : 'output'}"]`
      )
      assert.ok(copy && !copy.disabled, 'the completed body can be copied')
      await act(async () => copy.click())
      assert.equal(copied, body, 'Copy preserves the source, Unicode and trailing spaces')
      assert.ok(
        throughFrame <= 1,
        `body committed ${beforeFrame} times before the frame and ${throughFrame} times through it`
      )
    } finally {
      await view.close()
    }
  })
}

for (const mode of ['inline', 'paced', 'paged'] as const)
  test(`a covered ${mode} reply stays visible while its final read waits without offering stale Copy`, () =>
    coveredReplacement(mode))

async function coveredReplacement(mode: 'inline' | 'paced' | 'paged') {
  const user = item(0)
  const source = 'Already **visible**.' + ' Old words'.repeat(mode === 'inline' ? 0 : mode === 'paced' ? 20 : 70)
  const stream = {
    ...item(1),
    completed: false,
    text: { ...text('reply', source.slice(0, 512)), byteLength: String(source.length), complete: source.length <= 512 }
  }
  const body = 'Revised **answer**.\n\n' + 'full response '.repeat(50) + 'Final ✓  '
  const total = String(new TextEncoder().encode(body).length)
  const settled = {
    ...stream,
    completed: true,
    text: { ...text('reply', body.slice(0, 512), '1'), complete: false, byteLength: total }
  }
  let failRead!: (error: Error) => void
  const pending = new Promise<HistoryTextChunk>((_resolve, reject) => {
    failRead = reject
  })
  let reads = 0
  const view = await openHistory([user, stream], async (_session, textRef) => {
    const original = textRef.revision === '0'
    if (!original && ++reads === 1) return pending
    const length = original ? String(source.length) : total
    return {
      epoch: 'epoch',
      sequence: original ? 1 : 2,
      sessionId: 'session',
      textRef,
      startByte: '0',
      endByte: length,
      totalBytes: length,
      text: original ? source : body,
      beforeCursor: null,
      afterCursor: null,
      hasEarlier: false,
      hasLater: false
    }
  })
  const { act, window, container, history } = view
  const { HistoryTurn } = await import('../src/screens/history-turn')
  const { ReplyCoveredContext } = await import('../src/components/session-timeline/use-paced-text')
  let copied: string | undefined
  Object.defineProperty(window.navigator, 'clipboard', {
    value: {
      async writeText(source: string) {
        copied = source
      }
    }
  })
  const render = (covered: boolean, completed = false) => {
    const turn = {
      id: 'turn',
      sessionId: 'session',
      position: 0,
      status: completed ? 'completed' : 'working',
      startedAtMs: 1,
      settledAtMs: completed ? 2 : null,
      userMessage: user,
      modelId: text('model', 'Codex'),
      itemCount: 2,
      noticeCount: 0,
      finalAssistantMessage: completed ? settled : null
    } as unknown as TurnOverview
    return view.render(
      <ReplyCoveredContext.Provider value={covered}>
        <HistoryTurn history={history} turn={turn} active={!completed} modelLabel={(id) => id} />
      </ReplyCoveredContext.Provider>
    )
  }
  const markdown = () => container.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
  const copy = () => container.querySelector<HTMLButtonElement>('button[aria-label="Copy reply"]')
  try {
    if (mode === 'paced') window.document.documentElement.dataset.motion = 'full'
    await render(false)
    await act(async () => view.runFrame())
    const initial = markdown()
    const shown = initial?.textContent ?? ''
    assert.match(shown, /^Already visible/)
    if (mode === 'paged') assert.ok(shown.length > 512)
    if (mode === 'paced') assert.ok(shown.length < source.length / 2)
    await render(true)
    assert.ok(markdown() === initial, 'the visible reply remains mounted under Settings')
    await act(async () => history.event(2, { kind: 'itemChanged', sessionId: 'session', item: settled }))
    assert.ok(markdown() === initial, 'replacing the body retains the same element')
    await render(true, true)
    assert.equal(reads, 1)
    assert.equal(markdown()?.textContent, shown)
    assert.ok(!copy(), 'a pending replacement has no partial Copy')
    assert.ok(markdown() === initial, 'settling the Turn retains the same element')
    // A retired large body stays with its covered renderer, never in a second cache.
    await render(false, true)
    assert.match(container.textContent!, /Loading content/)
    if (mode === 'paged') assert.equal(markdown(), null)
    else {
      assert.equal(markdown()?.textContent, shown)
      assert.ok(markdown() === initial, 'the reply remains mounted when Settings closes')
    }
    await act(async () => failRead(new Error('Could not read the final reply.')))
    assert.match(container.textContent!, /Could not read the final reply/)
    if (mode !== 'paged') assert.match(container.textContent!, /Showing previously loaded content/)
    assert.equal(markdown()?.textContent, mode === 'paged' ? undefined : shown)
    assert.ok(!copy())
    const retry = [...container.querySelectorAll('button')].find((button) => button.textContent === 'Retry')!
    await act(async () => retry.click())
    assert.match(markdown()?.textContent ?? '', /^Revised answer.*Final ✓/s)
    await act(async () => copy()!.click())
    assert.equal(copied, body)
  } finally {
    await view.close()
  }
}

test('expanded Work keeps a focused non-final reply mounted when its Turn settles', async () => {
  const interim = { ...item(1), text: text('item-1:text', '[Read the details](https://example.test)'), completed: true }
  const view = await openHistory([item(0), interim])
  const { HistoryWork, history, window, container } = view
  const { SessionTurn } = await import('../src/components/session-timeline/session-turn')
  const { ReplyPlacement } = await import('../src/components/session-timeline/reply-placement')
  const final = item(2)
  const render = (status: 'working' | 'completed') => {
    const active = status === 'working'
    const turn = {
      id: 'turn',
      status,
      finalAssistantMessage: active ? null : final
    } as unknown as TurnOverview
    return view.render(
      <ReplyPlacement scope={history.scope} turnId={turn.id}>
        <SessionTurn
          user={null}
          bar={{ status }}
          defaultExpanded
          work={<HistoryWork history={history} turn={turn} active={active} />}
        />
      </ReplyPlacement>
    )
  }
  const link = () => container.querySelector<HTMLAnchorElement>('[data-slot="turn-work"] [data-item-id="item-1"] a')
  try {
    await render('working')
    const before = link()
    assert.ok(before, 'the interim reply is visible in Work')
    before.focus()
    assert.equal(window.document.activeElement, before)
    await render('completed')
    const after = link()
    assert.ok(after, 'the interim reply is still visible in expanded Work')
    assert.deepEqual(
      { sameNode: before === after, focused: window.document.activeElement === after },
      { sameNode: true, focused: true }
    )
  } finally {
    await view.close()
  }
})

test('the viewport captures a nested question answer outside an Item', async () => {
  const view = await openHistory()
  const { act, root, container, window } = view
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { HistoryEntry } = await import('../src/components/session-timeline/history-content')
  const viewports: import('../src/components/session-view/session-view').HistoryViewport[] = []
  try {
    await act(async () =>
      root.render(
        <SessionView
          composer={null}
          history={{
            firstVisiblePosition: 0,
            hasOlder: false,
            loading: false,
            onLoad() {},
            onViewport: (viewport) => viewports.push(viewport)
          }}
          timeline={
            <div data-turn-id="turn">
              <div data-item-id="work">Work</div>
              <HistoryEntry id="receipt">
                <div data-question-receipt="receipt">
                  <HistoryEntry id="answer">
                    <div id="answer-body">An answer in a kept receipt</div>
                  </HistoryEntry>
                </div>
              </HistoryEntry>
              <div data-item-id="final">Final answer</div>
            </div>
          }
        />
      )
    )
    const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    Object.defineProperty(scroller, 'scrollHeight', { value: 400 })
    Object.defineProperty(scroller, 'clientHeight', { value: 100 })
    for (const [element, top, height] of [
      [scroller, 0, 100],
      [container.querySelector('[data-turn-id]')!, -140, 400],
      [container.querySelector('[data-item-id="work"]')!, -100, 40],
      [container.querySelector('[data-question-receipt]')!, -60, 140],
      [container.querySelector('#answer-body')!, -10, 30],
      [container.querySelector('[data-item-id="final"]')!, 80, 50]
    ] as const) {
      element.getBoundingClientRect = () => window.DOMRect.fromRect({ y: top, width: 200, height })
    }
    await act(async () => {
      scroller.scrollTop = 140
      scroller.dispatchEvent(new window.Event('scroll'))
    })
    assert.deepEqual(viewports.at(-1), {
      visibleIds: ['turn'],
      anchorId: 'turn',
      anchorItemId: undefined,
      anchorEntryId: 'answer',
      following: false
    })
  } finally {
    await view.close()
  }
})
