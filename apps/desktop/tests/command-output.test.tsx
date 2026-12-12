import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { ReactNode } from 'react'
import type { HistoryReader } from '../src/app-source/history-reader'
import type { HistoryItem, TurnOverview } from '../src/generated/contracts'

async function mountOutput() {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const bindings = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    customElements: window.customElements,
    DOMRect: window.DOMRect,
    MutationObserver: window.MutationObserver,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: () => 1,
    cancelAnimationFrame: () => {},
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries(bindings)) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  return {
    React,
    container,
    render: (content: ReactNode) => React.act(async () => root.render(<TooltipProvider>{content}</TooltipProvider>)),
    async close() {
      await React.act(async () => root.unmount())
      for (const [name, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test('a trim keeps the mounted large output while its literal text advances', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolDetailContent } = await import('../src/components/session-timeline/tool-line')
  const initial = Array.from({ length: 900 }, (_, line) => `Line ${line} ${'visible text '.repeat(10)}\n`).join('')
  const trim = 13
  const tail = initial.slice(trim) + 'continued output\n'
  try {
    await render(React.createElement(ToolDetailContent, { command: 'script', failed: false, output: initial }))
    const pre = container.querySelector('pre.max-h-64')!
    const segments = [...pre.children]
    assert.ok(segments.length > 2)
    await render(<ToolDetailContent command="script" failed={false} output={tail} outputDroppedBytes={trim} />)
    assert.equal(container.querySelector('pre.max-h-64'), pre)
    assert.ok(pre.textContent === `[Output truncated: ${trim} bytes dropped]\n${tail}`, 'literal retained output')
    assert.ok(pre.children[1] === segments[1], 'trimming the head does not destroy the mounted output blocks')
  } finally {
    await close()
  }
})

test('extending or replacing open output keeps the same text and wrapping as a fresh open', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolDetailContent } = await import('../src/components/session-timeline/tool-line')
  const line = 'x'.repeat(63) + '\n'
  const repeated = line.repeat(256)
  let body = repeated.repeat(4) + line.repeat(255) + 'y'.repeat(64) + '\r'
  const compare = async (revision: string) => {
    await render(
      <>
        <ToolDetailContent failed={false} output={body} />
        <ToolDetailContent key={revision} failed={false} output={body} />
      </>
    )
    const [live, fresh] = container.querySelectorAll<HTMLPreElement>('pre.max-h-64')
    assert.ok(live && fresh)
    assert.ok(live.textContent === body, 'every literal character appears')
    const blocks = (pre: HTMLPreElement) =>
      [...pre.children].map((block) => ({
        length: block.textContent?.length,
        className: block.className,
        style: (block as HTMLElement).style.cssText
      }))
    assert.deepEqual(blocks(live), blocks(fresh), 'line boundaries and wrapping match natural segmentation')
  }
  try {
    await compare('initial')
    body += '\n' + '✓\tcontinued  '
    await compare('crlf')
    // Only the first two blocks still match. The changed line also moves a block boundary.
    body = repeated.repeat(2) + 'z'.repeat(129) + body.slice(repeated.length * 2 + 129)
    await compare('replaced')
    body += '\n' + repeated
    await compare('continued')
  } finally {
    await close()
  }
})

test('numbered output shares geometry only when the line breaks and non-digits match', async () => {
  const { repeatedOutputRun } = await import('../src/components/session-timeline/repeated-output-layout')
  const segments = ['1001', '2002', '3003', '4004'].map((id) => ({
    value: `row ${id}: 0.5 s\n`.repeat(256),
    lines: 256
  }))
  assert.deepEqual(repeatedOutputRun(segments), { start: 0, end: 4 })
  for (const replacement of ['40 4', '40004', '４００４', '400x']) {
    const last = { ...segments[3]!, value: segments[3]!.value.replace('4004', replacement) }
    assert.equal(repeatedOutputRun([...segments.slice(0, 3), last]), undefined)
  }
})

test('reopening a numbered log learns changed widths and invalidates old revisions and fonts', async () => {
  const { prepareOutputLayout } = await import('../src/components/session-timeline/repeated-output-layout')
  const { container, close } = await mountOutput()
  const css = Object.getOwnPropertyDescriptor(globalThis, 'CSS')
  Object.defineProperty(globalThis, 'CSS', {
    configurable: true,
    value: { supports: () => true, escape: (id: string) => id }
  })
  const key = { id: 'log', view: {}, revision: '1', dropped: 0 }
  const resize = Object.getOwnPropertyDescriptor(globalThis, 'ResizeObserver')
  let width = 400
  let notify: (() => void) | undefined
  Object.defineProperty(globalThis, 'ResizeObserver', {
    configurable: true,
    value: class {
      constructor(callback: (entries: { contentRect: { width: number } }[]) => void) {
        notify = () => callback([{ contentRect: { width } }])
      }
      observe() {}
      disconnect() {
        notify = undefined
      }
    }
  })
  const segments = [1, 2, 3, 4].map((id) => ({ value: `line ${id}\n`.repeat(256), lines: 256 }))
  let measurements = 0
  const openAndClose = () => {
    const pre = document.createElement('pre')
    pre.id = 'output'
    pre.style.fontSize = '12px'
    for (const segment of segments) {
      const block = document.createElement('span')
      block.textContent = segment.value
      block.getBoundingClientRect = () => {
        measurements++
        return DOMRect.fromRect({ width, height: width === 400 ? 3000 : 5000 })
      }
      pre.append(block)
    }
    container.append(pre)
    const cleanup = prepareOutputLayout(pre, segments, key)
    assert.ok(cleanup)
    notify?.()
    cleanup()
    pre.remove()
  }
  try {
    openAndClose()
    openAndClose()
    assert.equal(measurements, 1)
    key.revision = '2'
    openAndClose()
    document.documentElement.style.fontSize = '15px'
    openAndClose()
    assert.equal(measurements, 3)
    document.documentElement.dataset.font = 'geist'
    openAndClose()
    openAndClose()
    assert.equal(measurements, 4, 'a face change at the same size can change line wrapping')
    delete document.documentElement.dataset.font
    openAndClose()
    assert.equal(measurements, 5)
    width = 320
    openAndClose()
    assert.ok(measurements > 5, 'the new column is measured on its first opening')
    const measured = measurements
    openAndClose()
    assert.equal(measurements, measured, 'the next opening can use that geometry directly')
  } finally {
    if (resize) Object.defineProperty(globalThis, 'ResizeObserver', resize)
    else Reflect.deleteProperty(globalThis, 'ResizeObserver')
    if (css) Object.defineProperty(globalThis, 'CSS', css)
    else Reflect.deleteProperty(globalThis, 'CSS')
    await close()
  }
})

test('wide logical output lines keep native wrapped geometry', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolDetailContent } = await import('../src/components/session-timeline/tool-line')
  const output = `${'short words '.repeat(40)}\n`.repeat(300)
  try {
    await render(React.createElement(ToolDetailContent, { command: 'script', failed: false, output }))
    const pre = container.querySelector('pre.max-h-64')!
    assert.ok(pre.textContent === output, 'literal output remains intact')
    const segments = [...pre.querySelectorAll<HTMLElement>(':scope > span')]
    assert.ok(segments.length > 1)
    assert.ok(segments.every((segment) => !segment.style.containIntrinsicBlockSize))
  } finally {
    await close()
  }
})

test('completing an already open output preserves its reading position', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolDetailContent } = await import('../src/components/session-timeline/tool-line')
  const output = `${'short words '.repeat(40)}\n`.repeat(1500)
  const css = Object.getOwnPropertyDescriptor(globalThis, 'CSS')
  Object.defineProperty(globalThis, 'CSS', {
    configurable: true,
    value: { supports: () => true, escape: (value: string) => value }
  })
  try {
    await render(<ToolDetailContent command="script" failed={false} output={output} />)
    const pre = container.querySelector('pre.max-h-64')!
    const blocks = [...pre.querySelectorAll<HTMLElement>(':scope > span')]
    const scrollTop = 10000
    pre.scrollTop = scrollTop
    blocks[0]!.getBoundingClientRect = () => {
      // WebKit clamps a pending scroll offset when its layout range shrinks.
      if (blocks.some((block) => getComputedStyle(block).display === 'none')) pre.scrollTop = 0
      return DOMRect.fromRect({ width: 600, height: 3000 })
    }
    await render(<ToolDetailContent command="script" failed={false} output={output} settledOutput />)
    assert.equal(container.querySelector('pre.max-h-64'), pre)
    assert.equal(pre.scrollTop, scrollTop)
  } finally {
    if (css) Object.defineProperty(globalThis, 'CSS', css)
    else Reflect.deleteProperty(globalThis, 'CSS')
    await close()
  }
})

test('a ready live trim shows its body and drop count together on the row frame', async () => {
  const { React, container, render, close } = await mountOutput()
  const { TimelineDetailContext } = await import('../src/components/session-timeline/timeline-detail')
  const { HistoryWork } = await import('../src/screens/history-work')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const initial = 'prefix' + 'b'.repeat(700)
  const output = {
    preview: initial.slice(0, 512),
    complete: false,
    byteLength: String(initial.length),
    textRef: { id: 'call:output', revision: '1' }
  }
  const item: HistoryItem = {
    id: 'call',
    sessionId: 'session',
    turnId: 'turn',
    position: 1,
    kind: 'commandExecution',
    completed: false,
    createdAtMs: 1,
    text: { preview: '', complete: true, byteLength: '0', textRef: { id: 'call:text', revision: '1' } },
    work: {
      title: { preview: 'script', complete: true, byteLength: '6', textRef: { id: 'call:title', revision: '1' } },
      status: 'running',
      output,
      outputDroppedBytes: 0,
      changeCount: 0
    }
  }
  const reader = {
    async items() {
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId: 'session',
        parentId: 'turn',
        collectionRevision: null,
        entries: [item],
        beforeCursor: null,
        afterCursor: null,
        hasOlder: false,
        hasNewer: false
      }
    },
    async text() {
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId: 'session',
        textRef: output.textRef,
        startByte: '0',
        endByte: output.byteLength,
        totalBytes: output.byteLength,
        text: initial,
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
  const turn = { id: 'turn', sessionId: 'session', status: 'working' } as TurnOverview
  const displayed = () => container.querySelector('pre.max-h-64')?.textContent
  try {
    await render(
      <TimelineDetailContext.Provider value={{ toolCalls: 'open', commandOutput: 'open', reasoning: 'folded' }}>
        <HistoryWork history={history} turn={turn} active />
      </TimelineDetailContext.Provider>
    )
    await React.act(() => setImmediate())
    assert.equal(displayed(), initial)
    const tail = initial.slice(6) + 'new tail'
    await React.act(async () =>
      history.event(2, {
        kind: 'contentAppended',
        sessionId: 'session',
        itemId: 'call',
        field: 'output',
        previousRevision: output.textRef.revision,
        value: {
          ...output,
          preview: tail.slice(0, 512),
          byteLength: String(tail.length),
          textRef: { ...output.textRef, revision: '2' }
        },
        fragment: 'new tail',
        trimStartBytes: 6,
        outputDroppedBytes: 6
      })
    )
    const trimmed = `[Output truncated: 6 bytes dropped]\n${tail}`
    // The row is paced: until its frame it still shows the previous body without a notice,
    // never the trimmed body beside a stale count or the reverse.
    assert.ok([initial, trimmed].includes(displayed()!), 'the displayed body and notice match before the frame')
    // No animation frame comes in this harness, so the row publishes on its 100 ms fallback.
    await React.act(() => new Promise((resolve) => setTimeout(resolve, 150)))
    assert.ok(displayed() === trimmed, 'the displayed body and notice match')
  } finally {
    await close()
    history.close()
  }
})

test('a failed call says so beside its intent, and a non-zero exit code alone says it once', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolLine } = await import('../src/components/session-timeline/tool-line')
  const call = { id: 'bash', kind: 'command', verb: 'Ran', target: 'pnpm test', intent: 'Run tests' } as const
  const trailing = () => container.querySelector('[data-slot="tool-line"]')!.textContent
  try {
    await render(<ToolLine call={{ ...call, status: 'failed', command: 'pnpm test' }} />)
    assert.equal(trailing(), 'Run testsfailed')
    await render(<ToolLine call={{ ...call, status: 'failed', exitCode: 1, command: 'pnpm test' }} />)
    assert.equal(trailing(), 'Run testsexit 1')
    await render(<ToolLine call={{ ...call, status: 'succeeded', command: 'pnpm test' }} />)
    assert.equal(trailing(), 'Run tests')
  } finally {
    await close()
  }
})

test('a named file opens from its name without folding the row, and no control nests in another', async () => {
  const { React, container, render, close } = await mountOutput()
  const { ToolLine } = await import('../src/components/session-timeline/tool-line')
  const { OpenFileContext } = await import('../src/components/session-timeline/file-reference')
  const opened: string[] = []
  const call = {
    id: 'read',
    kind: 'read',
    verb: 'Read',
    target: 'docs/status.md',
    path: 'docs/status.md',
    status: 'succeeded',
    output: 'Status'
  } as const
  try {
    await render(
      <OpenFileContext.Provider value={{ destination: 'side-panel', open: ({ path }) => opened.push(path) }}>
        <ToolLine call={call} />
      </OpenFileContext.Provider>
    )
    const toggle = container.querySelector<HTMLButtonElement>('[data-slot="tool-line"] button[aria-expanded]')!
    const name = container.querySelector<HTMLButtonElement>('button[title="Open docs/status.md in the side panel"]')!
    assert.equal(container.querySelector('button button'), null)
    // The row's text names the toggle, the file name included.
    const label = container.querySelector(`[id="${toggle.getAttribute('aria-labelledby')}"]`)!
    assert.match(label.textContent, /Read\s*docs\/status\.md/)

    await React.act(async () => name.click())
    assert.deepEqual(opened, ['docs/status.md'])
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')

    await React.act(async () => toggle.click())
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    assert.equal(container.querySelector('[data-slot="tool-line"] pre')?.textContent, 'Status')

    // With nowhere to open it, the name is plain text inside the one disclosure.
    await render(<ToolLine call={call} />)
    assert.equal(container.querySelectorAll('[data-slot="tool-line"] button').length, 1)
    assert.match(container.querySelector('[data-slot="tool-line"] > button')!.textContent, /Read\s*docs\/status\.md/)
  } finally {
    await close()
  }
})
