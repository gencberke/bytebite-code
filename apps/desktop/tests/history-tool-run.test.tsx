import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type {
  HistoryFileChange,
  HistoryItem,
  HistoryPage,
  HistoryTextChunk,
  HistoryTextRef,
  HistoryTextValue,
  HistoryWindow,
  TurnOverview
} from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * Every call of a long tool run stays reachable (GEN-160). jsdom has no layout, so the test lays the
 * history out itself: every displayed row is ROW px tall in document order and the viewport shows
 * VIEW px of it. Rows inside a folded run occupy no space.
 */
const ROW = 40,
  VIEW = 400,
  PAGE = 100

const text = (id: string, preview: string): HistoryTextValue => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision: '1' }
})
const part = (index: number) => `history part ${String(index).padStart(4, '0')}`
/** Position 0 is the user message; position p > 0 is command p - 1. */
function item(position: number): HistoryItem {
  const id = `item-${position}`
  return {
    id,
    sessionId: 'session',
    turnId: 'turn',
    position,
    kind: position ? 'commandExecution' : 'userMessage',
    completed: true,
    createdAtMs: position,
    text: text(`${id}:text`, position ? '' : 'Run many commands'),
    work: position
      ? {
          title: text(`${id}:title`, part(position - 1)),
          status: 'succeeded',
          output: text(`${id}:output`, ''),
          outputDroppedBytes: 0,
          changeCount: 0
        }
      : null
  }
}

type Script = {
  /** Items in the Turn when the work view opens. */
  total: number
  newerGate?: Promise<void>
  /** Windows already resident before the view mounts, as engine requests. */
  resident?: HistoryWindow[]
  /** Reads inside this unread range of positions return nothing. */
  empty?: [number, number]
  /** The Turn has settled, so its work opens at the first page and nothing follows it. */
  settled?: boolean
  /** An assistant reply separates the commands at this position. */
  separator?: number
  workItems?: HistoryItem[]
  files?: HistoryFileChange[]
  textBodies?: Record<string, string>
}

async function openTurn(script: Script) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  const observers = new Set<(entries: ResizeObserverEntry[]) => void>()
  class ResizeObserverStub {
    private callback: (entries: ResizeObserverEntry[]) => void
    constructor(callback: (entries: ResizeObserverEntry[]) => void) {
      this.callback = callback
    }
    observe() {
      observers.add(this.callback)
    }
    disconnect() {
      observers.delete(this.callback)
    }
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['CustomEvent', window.CustomEvent],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { HistoryWork } = await import('../src/screens/history-work')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  let total = script.total,
    mounted = false
  const reads: HistoryWindow[] = []
  const textReads: string[] = []
  const page = (from: number, to: number): HistoryPage<HistoryItem> => ({
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: 'turn',
    collectionRevision: null,
    entries: Array.from({ length: Math.max(0, to - from) }, (_, index) => {
      const row = item(from + index)
      const provided = script.workItems?.[row.position - 1]
      if (provided) return provided
      return row.position === script.separator
        ? { ...row, kind: 'assistantMessage', text: text(`${row.id}:text`, 'Between commands'), work: null }
        : row
    }),
    beforeCursor: to > from ? `before:${from}` : null,
    afterCursor: to > from ? `after:${to}` : null,
    hasOlder: from > 0,
    hasNewer: to < total
  })
  const serve = (request: HistoryWindow) => {
    if (request.kind === 'latest') return page(Math.max(0, total - PAGE), total)
    if (request.kind === 'first') return page(0, Math.min(total, PAGE))
    if (request.kind === 'before') {
      const boundary = Number(request.cursor.split(':')[1])
      return page(Math.max(0, boundary - PAGE), boundary)
    }
    if (request.kind === 'after') {
      const boundary = Number(request.cursor.split(':')[1])
      return page(boundary, Math.min(total, boundary + PAGE))
    }
    throw new Error(`unexpected ${request.kind} read`)
  }
  const reader = {
    async items(_session: string, _turn: string, _collection: string, request: HistoryWindow) {
      if (mounted) reads.push(request)
      if (request.kind === 'after' && script.newerGate) await script.newerGate
      await setImmediate()
      const boundary = 'cursor' in request ? Number(request.cursor.split(':')[1]) : -1
      if (mounted && script.empty && boundary > script.empty[0] && boundary < script.empty[1])
        return { ...page(boundary, boundary), hasOlder: true, hasNewer: true }
      return serve(request)
    },
    async changes(_session: string, itemId: string) {
      return { ...page(0, total), parentId: itemId, entries: script.files ?? [] }
    },
    async text(sessionId: string, textRef: HistoryTextRef): Promise<HistoryTextChunk> {
      textReads.push(textRef.id)
      const body = script.textBodies?.[textRef.id]
      assert.ok(body, `unexpected text read for ${textRef.id}`)
      const length = String(Buffer.byteLength(body))
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId,
        textRef,
        startByte: '0',
        endByte: length,
        totalBytes: length,
        text: body,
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
  const items = history.items('turn', 'all')
  for (const request of script.resident ?? []) await items.request(request)
  mounted = true
  const turn = {
    id: 'turn',
    sessionId: 'session',
    position: 0,
    status: script.settled ? 'completed' : 'working',
    finalAssistantMessage: null
  } as unknown as TurnOverview

  const container = window.document.getElementById('root')!
  // The fake layout: displayed rows stack in document order below the scroll top.
  let scrollTop = 0
  const scrollerOf = () => container.querySelector<HTMLElement>('[data-slot="history-scroll"]')
  const laidOut = () =>
    [
      ...container.querySelectorAll<HTMLElement>(
        '.contents[data-history-entry] > *, [data-item-id][data-history-entry], div.h-px[aria-hidden], [data-slot="history-content"]'
      )
    ].filter((element) => !element.parentElement?.closest('[data-item-id][data-history-entry]'))
  const rect = (top: number, height: number) => window.DOMRect.fromRect({ x: 0, y: top, width: 600, height })
  // Layout is recomputed only when the DOM or the scroll position changes.
  const mutations = new window.MutationObserver(() => {})
  mutations.observe(container, { childList: true, subtree: true, attributes: true })
  let revision = 0
  let cache: { key: string; rows: HTMLElement[]; laid: Set<HTMLElement>; boxes: Map<HTMLElement, DOMRect> } | undefined
  const layout = () => {
    if (mutations.takeRecords().length) revision++
    const key = `${revision}:${scrollTop}`
    if (cache?.key === key) return cache
    const rows = laidOut()
    let top = -scrollTop
    const boxes = new Map<HTMLElement, DOMRect>()
    for (const row of rows) {
      const height = row.matches('div.h-px') ? 1 : ROW
      boxes.set(row, rect(top, height))
      top += height
    }
    cache = { key, rows, laid: new Set(rows), boxes }
    return cache
  }
  let markerReads = 0
  window.HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    if (this.hasAttribute('data-history-entry')) markerReads++
    if (this.dataset.slot === 'history-scroll') return rect(0, VIEW)
    const { rows, laid, boxes } = layout()
    const known = boxes.get(this)
    if (known) return known
    let owner: HTMLElement | null = this.parentElement
    while (owner && !laid.has(owner)) owner = owner.parentElement
    let box: DOMRect
    if (owner) box = boxes.get(owner)!
    else {
      const inside = rows.filter((row) => this.contains(row)).map((row) => boxes.get(row)!)
      const top = Math.min(...inside.map((box) => box.top))
      box = inside.length ? rect(top, Math.max(...inside.map((box) => box.bottom)) - top) : rect(0, 0)
    }
    boxes.set(this, box)
    return box
  }
  const contentHeight = () => layout().rows.reduce((height, row) => height + (row.matches('div.h-px') ? 1 : ROW), 0)

  const root = createRoot(container)
  await React.act(async () => {
    root.render(
      <TooltipProvider>
        <SessionView
          composer={null}
          timeline={
            <div data-turn-id="turn">
              <HistoryWork history={history} turn={turn} active={!script.settled} />
            </div>
          }
        />
      </TooltipProvider>
    )
  })
  const scroller = scrollerOf()!
  Object.defineProperty(scroller, 'scrollTop', {
    configurable: true,
    get: () => scrollTop,
    set(value: number) {
      scrollTop = Math.max(0, Math.min(value, Math.max(0, contentHeight() - VIEW)))
    }
  })
  // A real scroll position change reports itself with a scroll event, as following does.
  scroller.scrollTo = ((options: ScrollToOptions) => {
    const before = scrollTop
    scroller.scrollTop = options.top ?? scrollTop
    if (scrollTop !== before) queueMicrotask(() => scroller.dispatchEvent(new window.Event('scroll')))
  }) as typeof scroller.scrollTo
  Object.defineProperty(scroller, 'scrollHeight', { configurable: true, get: contentHeight })
  Object.defineProperty(scroller, 'clientHeight', { configurable: true, get: () => VIEW })
  const settle = async (rounds = 100) => {
    for (let round = 0; round < rounds; round++)
      await React.act(async () => {
        for (const observer of observers) observer([])
        await setImmediate()
      })
  }
  await settle()
  /** The calls on screen, top first, with their offsets from the viewport top. */
  const inView = () =>
    [...container.querySelectorAll<HTMLElement>('[data-item-id][data-history-entry]')]
      .map((row) => ({ part: row.textContent?.match(/history part \d{4}/)?.[0], top: row.getBoundingClientRect().top }))
      .filter((row) => row.top + ROW > 0 && row.top < VIEW)
  return {
    container,
    settle,
    markerReads: () => markerReads,
    anchor: () => items.visibleAnchorId(),
    headers: () => [...container.querySelectorAll('[data-slot="tool-run"] > span > button')],
    async load(window: HistoryWindow) {
      await React.act(async () => {
        assert.equal(await items.request(window), true)
      })
    },
    reads,
    textReads,
    inView,
    readsOf: (kind: string) =>
      reads.filter((read) => read.kind === kind).map((read) => ('cursor' in read ? read.cursor : '')),
    repeated: () => reads.map((read) => JSON.stringify(read)).filter((read, index, all) => all.indexOf(read) !== index),
    resident: () => items.entries().map((row) => row.position),
    atEnd: () => scrollTop === Math.max(0, contentHeight() - VIEW),
    folded: () => !!container.querySelector('[data-slot="tool-run"] > span > button[aria-expanded="false"]'),
    async update(row: HistoryItem) {
      await React.act(async () => {
        script.workItems![row.position - 1] = row
        history.event(1001 + total, { kind: 'itemChanged', sessionId: 'session', item: row })
      })
    },
    async grow(count: number) {
      await React.act(async () => {
        for (let index = 0; index < count; index++) {
          total++
          const position = total - 1
          history.event(1000 + total, {
            kind: 'itemChanged',
            sessionId: 'session',
            item: script.workItems?.[position - 1] ?? item(position)
          })
        }
      })
    },
    async expand() {
      const header = container.querySelector<HTMLElement>(
        '[data-slot="tool-run"] > span > button[aria-expanded="false"]'
      )
      assert.ok(header, 'a folded tool run')
      await React.act(async () => header.click())
      await settle()
    },
    async click(button: HTMLButtonElement) {
      await React.act(async () => button.click())
      await settle(4)
    },
    /** Moves the view without settling, as one reader scroll step. */
    async scrollBy(delta: number) {
      await React.act(async () => {
        scroller.scrollTop = scrollTop + delta
        scroller.dispatchEvent(new window.Event('scroll'))
      })
    },
    /** Layout passes and history version changes inspect the view again, as live content does. */
    async inspect() {
      await React.act(async () => {
        scroller.dispatchEvent(new window.Event('scroll'))
      })
      await settle()
    },
    close: async () => {
      await React.act(async () => root.unmount())
      history.close()
      for (const [name, descriptor] of previous) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test('history tool titles show the command target and named or counted file changes', async () => {
  const command = 'cargo test -p engine backpressure'
  const commandItem = item(1)
  commandItem.work = {
    ...commandItem.work!,
    title: text('command:title', command),
    action: { kind: 'command', target: 'cargo test' }
  }
  const create = item(2)
  create.kind = 'tool'
  create.work = {
    ...create.work!,
    title: text('write:title', 'Write'),
    action: { kind: 'create', target: 'docs/notes.md' }
  }
  const files = item(3)
  files.kind = 'fileChange'
  files.work = {
    ...files.work!,
    title: text('files:title', ''),
    action: { kind: 'edit', target: '' },
    changeCount: 2
  }
  const turn = await openTurn({
    total: 4,
    settled: true,
    workItems: [commandItem, create, files],
    files: ['README.md', 'todo.md'].map((path, position) => ({
      id: path,
      position,
      path: text(`${path}:path`, path),
      change: text(`${path}:change`, position === 0 ? 'update' : 'add'),
      diff: text(`${path}:diff`, '')
    }))
  })
  try {
    await turn.expand()
    assert.match(turn.headers()[0]!.textContent, /Ran 1 command, created 1 file/)
    const button = (row: HistoryItem) => {
      const disclosure = turn.container.querySelector<HTMLButtonElement>(
        `[data-item-id="${row.id}"] [data-slot="tool-line"] > button`
      )
      assert.ok(disclosure, `a disclosure for ${row.kind}`)
      return disclosure
    }
    const commandRow = button(commandItem)
    assert.match(commandRow.textContent, /Ran\s*cargo test$/)
    assert.doesNotMatch(turn.container.textContent, /backpressure/)
    await turn.click(commandRow)
    assert.equal(commandRow.parentElement?.querySelector('pre')?.textContent, command)
    assert.match(turn.container.textContent, /Created\s*docs\/notes\.md/)
    const filesRow = button(files)
    assert.match(filesRow.textContent, /Edited\s*2 files$/)
    assert.doesNotMatch(turn.container.textContent, /README\.md|todo\.md/)
    await turn.click(filesRow)
    assert.match(turn.container.textContent, /Edited\s*README\.md/)
    assert.match(turn.container.textContent, /Created\s*todo\.md/)
  } finally {
    await turn.close()
  }
})

test('a call shows how its command ended, how long it took and which MCP tool ran', async () => {
  const failed = item(1)
  failed.work = {
    ...failed.work!,
    status: 'failed',
    action: { kind: 'command', target: 'pnpm test', exitCode: 2, durationMs: 65_400 }
  }
  const lookup = {
    ...item(2),
    kind: 'mcpToolCall',
    text: text('mcp:input', JSON.stringify({ limit: 5, query: 'open bugs' })),
    work: { ...item(2).work!, title: text('mcp:title', 'linear.list_issues') }
  } satisfies HistoryItem
  const turn = await openTurn({ total: 3, settled: true, workItems: [failed, lookup] })
  try {
    await turn.expand()
    const row = (item: HistoryItem) =>
      turn.container.querySelector(`[data-item-id="${item.id}"] [data-slot="tool-line"]`)!.textContent
    assert.match(row(failed), /Tried to run\s*pnpm test\s*exit 2\s*1m 5s/)
    assert.match(row(lookup), /Used\s*linear · list issues · open bugs/)
  } finally {
    await turn.close()
  }
})

test('saved tool inputs can be read on demand and a shell row keeps its command', async () => {
  const input = JSON.stringify({ query: 'find this detail '.repeat(40) })
  const tool = {
    ...item(1),
    kind: 'tool',
    text: { ...text('lookup:input', input.slice(0, 512)), complete: false, byteLength: String(input.length) },
    work: { ...item(1).work!, title: text('lookup:title', 'Lookup') }
  } satisfies HistoryItem
  const command = 'git status --short'
  const shell = {
    ...item(2),
    kind: 'tool',
    text: text('shell:input', JSON.stringify({ command })),
    work: {
      ...item(2).work!,
      title: text('shell:title', command),
      action: { kind: 'command', target: 'git status' }
    }
  } satisfies HistoryItem
  const withoutInput = {
    ...item(3),
    kind: 'tool',
    work: { ...item(3).work!, title: text('empty:title', 'Image view') }
  } satisfies HistoryItem
  const turn = await openTurn({
    total: 4,
    settled: true,
    workItems: [tool, shell, withoutInput],
    textBodies: { [tool.text.textRef.id]: input }
  })
  try {
    const row = (item: HistoryItem) =>
      turn.container.querySelector(`[data-item-id="${item.id}"] [data-slot="tool-line"]`)!
    assert.deepEqual(turn.textReads, [])
    await turn.expand()
    assert.deepEqual(turn.textReads, [], 'opening the run does not read a folded call’s input')
    assert.equal(row(withoutInput).querySelector('button'), null)
    const lookup = row(tool).querySelector('button')
    assert.ok(lookup, 'captured input alone makes the call expandable')
    await turn.click(lookup)
    const shown = row(tool).querySelector('pre[aria-label="Tool input"]')!.textContent
    assert.match(shown, /^\{\n  "query": "find this detail/, 'the input is laid out for reading')
    assert.deepEqual(JSON.parse(shown), JSON.parse(input), 'and keeps every value')
    assert.deepEqual(turn.textReads, [tool.text.textRef.id])
    await turn.click(row(shell).querySelector('button')!)
    assert.equal(row(shell).querySelector('pre')?.textContent, command)
  } finally {
    await turn.close()
  }
})

test('a command target lets the run open without reading the folded command', async () => {
  const command = "cat <<'END'\n" + 'literal $HOME and trailing spaces  \n'.repeat(256) + 'END'
  const output = 'literal result  \nnext line\t\n'
  const titleId = 'shell:title'
  const shell = {
    ...item(1),
    kind: 'tool',
    work: {
      ...item(1).work!,
      title: { ...text(titleId, command.slice(0, 512)), complete: false, byteLength: String(command.length) },
      action: { kind: 'command', target: 'cat' },
      output: text('shell:output', output)
    }
  } satisfies HistoryItem
  const turn = await openTurn({ total: 2, settled: true, workItems: [shell], textBodies: { [titleId]: command } })
  const copied: string[] = []
  Object.defineProperty(navigator, 'clipboard', {
    value: {
      async writeText(value: string) {
        copied.push(value)
      }
    }
  })
  try {
    await turn.expand()
    assert.deepEqual(turn.textReads, [], 'opening the run alone does not read the full command')
    const row = turn.container.querySelector(`[data-item-id="${shell.id}"] [data-slot="tool-line"]`)!
    const detail = row.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')
    assert.ok(detail, 'the target gives the folded command a disclosure')
    assert.match(detail.textContent, /Ran\s*cat/)
    await turn.click(detail)
    assert.deepEqual(turn.textReads, [titleId], 'the detail loads the command once')
    assert.deepEqual(
      [...row.querySelectorAll('pre')].map((body) => body.textContent),
      [command, output]
    )
    const copy = row.querySelector<HTMLButtonElement>('button[aria-label="Copy output"]')
    assert.ok(copy && !copy.disabled)
    await turn.click(copy)
    assert.deepEqual(copied, [output], 'copy still writes the literal output')
  } finally {
    await turn.close()
  }
})

test('Thinking and tool activity fold together up to a reply and keep live work and failures visible', async () => {
  const thought = (position: number, completed = true): HistoryItem => ({
    ...item(position),
    kind: 'reasoning',
    completed,
    text: text(`thought-${position}`, `Inspect result ${position}.`),
    work: null
  })
  const failed = item(7)
  failed.work!.status = 'failed'
  const workItems: HistoryItem[] = [
    thought(1),
    item(2),
    thought(3),
    item(4),
    { ...item(5), kind: 'assistantMessage', text: text('update', 'Checking results.'), work: null },
    thought(6),
    failed,
    thought(8, false)
  ]
  const turn = await openTurn({ total: 9, workItems })
  try {
    assert.equal(turn.headers().length, 2)
    assert.match(turn.headers()[0]!.textContent, /Ran 2 commands/)
    assert.match(turn.container.textContent, /Checking results.*failed.*Thinking/)
    assert.match(turn.headers()[1]!.textContent!, /Thinking/)
    assert.equal(turn.container.querySelectorAll('[data-slot="reasoning-row"]').length, 0)
    await turn.expand()
    const group = turn.container.querySelector('[data-slot="tool-run"]')!
    assert.match(group.textContent!, /Thinking.*history part 0001.*Thinking.*history part 0003/)
    await turn.click(group.querySelector<HTMLButtonElement>('[data-slot="reasoning-row"] button')!)
    assert.match(group.textContent!, /Inspect result 1/)
    assert.doesNotMatch(group.textContent!, /Inspect result 3/)
  } finally {
    await turn.close()
  }
})

test('the first command after Thinking names its target in the folded group', async () => {
  const running = item(2)
  running.work!.status = 'running'
  running.completed = false
  const thought: HistoryItem = { ...item(1), kind: 'reasoning', text: text('thought', 'Read status.'), work: null }
  const turn = await openTurn({ total: 3, workItems: [thought, running] })
  try {
    assert.match(turn.headers()[0]!.textContent!, /Running a command.*history part 0001/)
    assert.equal(turn.container.querySelector('[data-slot="tool-line"]'), null)
    await turn.expand()
    assert.ok(turn.container.querySelector('[data-work-status="running"] button'))
    assert.doesNotMatch(turn.container.textContent, /Read status/)
  } finally {
    await turn.close()
  }
})

test('a running command joins the same header and keeps its open details when it finishes', async () => {
  const running = item(3)
  running.work!.status = 'running'
  running.completed = false
  const workItems = [item(1), item(2), running]
  const turn = await openTurn({ total: 3, workItems })
  try {
    const header = turn.headers()[0]!
    const scroller = turn.container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    const height = scroller.scrollHeight
    await turn.grow(1)
    await turn.settle(4)
    assert.equal(turn.headers()[0], header)
    assert.match(header.textContent!, /Ran 2 commands.*history part 0002/)
    assert.equal(scroller.scrollHeight, height)
    await turn.expand()
    const command = turn.container.querySelector<HTMLButtonElement>('[data-work-status="running"] button')!
    await turn.click(command)
    await turn.update(item(3))
    assert.equal(turn.container.querySelector('[data-item-id="item-3"] button'), command)
    assert.equal(command.getAttribute('aria-expanded'), 'true')
    assert.equal(header.textContent, 'Ran 3 commands')
  } finally {
    await turn.close()
  }
})

test('saved blank reasoning has no disclosure and readable reasoning still opens', async () => {
  const reasoning = ['', '  \n\t', 'Compare the results.'].map((body, index): HistoryItem => ({
    ...item(index + 1),
    kind: 'reasoning',
    text: text(`reasoning:${index}`, body),
    work: null
  }))
  const turn = await openTurn({ total: 4, settled: true, workItems: reasoning })
  try {
    const buttons = turn.container.querySelectorAll<HTMLButtonElement>('[data-slot="reasoning-row"] > button')
    assert.equal(buttons.length, 1)
    assert.doesNotMatch(turn.container.textContent, /Compare the results/)
    await turn.click(buttons[0]!)
    assert.match(turn.container.textContent, /Compare the results/)
  } finally {
    await turn.close()
  }
})

const parts = (count: number) => Array.from({ length: count }, (_, index) => part(index))

/** An active Turn whose folded run grew to `calls` calls while its view followed the latest call. */
async function grownRun(calls = 350) {
  const turn = await openTurn({ total: 7 })
  await turn.grow(calls + 1 - 7)
  await turn.settle()
  return turn
}

test('a new command in a folded live run keeps the transcript still while its history read is pending', async () => {
  let release!: () => void
  const newerGate = new Promise<void>((resolve) => {
    release = resolve
  })
  const workItems = Array.from({ length: 15 }, (_, index): HistoryItem => ({
    ...item(index + 1),
    kind: 'assistantMessage',
    work: null,
    text: text(`message-${index}`, 'Inspecting the result.')
  }))
  const turn = await openTurn({ total: workItems.length + 2, workItems, newerGate })
  try {
    const scroller = turn.container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    const before = scroller.scrollTop
    assert.ok(before > 0 && turn.atEnd(), 'the reader is following a conversation that overflows')
    await turn.grow(1)
    await turn.settle(4)
    assert.equal(turn.readsOf('after').length, 1)
    const pending = scroller.scrollTop
    release()
    await turn.settle(4)
    assert.match(turn.headers().at(-1)!.textContent, /Ran 2 commands/i)
    assert.deepEqual(
      [pending, scroller.scrollTop],
      [before, before],
      'the folded group grew without an intermediate scroll'
    )
  } finally {
    release()
    await turn.close()
  }
})

test('a folded run that keeps growing retains its first and latest calls instead of rereading them', async () => {
  const turn = await grownRun()
  try {
    for (let poke = 0; poke < 4; poke++) await turn.inspect()
    assert.deepEqual(turn.repeated(), [], 'no page is read again after retention released it')
    const resident = turn.resident()
    assert.ok(resident.includes(1) && resident.includes(350), 'the first and the latest call stay resident')
    assert.ok(resident.length <= 2 * PAGE, `the folded run keeps at most its two end pages (${resident.length} rows)`)
    assert.ok(turn.folded())
  } finally {
    await turn.close()
  }
})

test('opening a long folded run makes every call reachable while the reading position holds', async () => {
  const allParts = parts(350)
  const turn = await grownRun(allParts.length)
  try {
    const grown = turn.reads.length
    await turn.expand()
    assert.ok(turn.atEnd(), 'the view still follows the latest call')
    const seen = new Set<string>()
    for (let step = 0; step < 200; step++) {
      for (const row of turn.inView()) if (row.part) seen.add(row.part)
      if (seen.size === allParts.length) break
      await turn.scrollBy(-VIEW)
      const before = turn.inView()[0]
      await turn.settle(8)
      const after = turn.inView()[0]
      assert.deepEqual(after, before, `the call at the top keeps its place (step ${step})`)
    }
    assert.deepEqual(
      allParts.filter((name) => !seen.has(name)),
      [],
      'every call between the first and the latest one is reachable'
    )
    const opened = turn.reads.slice(grown).map((read) => JSON.stringify(read))
    assert.equal(new Set(opened).size, opened.length, `each released page is read once on the way up: ${opened}`)
  } finally {
    await turn.close()
  }
})

test('scrolling to an intermediate live page edge keeps the visible call when newer work arrives', async () => {
  let release!: () => void
  const newerGate = new Promise<void>((resolve) => {
    release = resolve
  })
  const turn = await openTurn({ total: PAGE + 20, resident: [{ kind: 'first' }], newerGate })
  try {
    await turn.expand()
    assert.ok(turn.atEnd(), 'starts at the end of the loaded page')
    assert.deepEqual(turn.readsOf('after'), [`after:${PAGE}`], 'the next history request is held')
    await turn.scrollBy(-VIEW / 2)
    await turn.scrollBy(VIEW / 2 - 20)
    const anchor = turn.inView()[0]
    assert.ok(anchor?.part, 'a specific call is at the reading position near the page edge')

    release()
    await turn.settle(8)
    assert.ok(turn.resident().includes(PAGE + 19), 'the next page still installs')
    assert.deepEqual(turn.inView()[0], anchor, 'arrival preserves the reading position at the intermediate edge')
    assert.ok(!turn.atEnd(), 'the remaining calls are left below the reader')

    const scroller = turn.container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    await turn.scrollBy(scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop)
    await turn.settle(8)
    assert.ok(turn.atEnd(), 'the reader can still resume following at the true latest call')
  } finally {
    release()
    await turn.close()
  }
})

test('a resize below a reader does not remeasure every call of a fully resident page', async () => {
  const turn = await openTurn({ total: PAGE - 3 })
  try {
    await turn.expand()
    await turn.scrollBy(-VIEW)
    await turn.settle(2)
    const anchor = turn.anchor()
    assert.ok(anchor)
    const before = turn.markerReads()
    await turn.settle(3)
    assert.ok(turn.markerReads() - before < PAGE, 'passive layout does not scan the full command list')
    assert.equal(turn.anchor(), anchor)
    await turn.scrollBy(-VIEW)
    assert.notEqual(turn.anchor(), anchor, 'reader movement still updates the anchor')
  } finally {
    await turn.close()
  }
})

test('delegated children that arrive one page at a time stay one group with every line', async () => {
  // As a lead delegates: each `delegate` call, then its child, each read as its own live page.
  const delegateCall = (position: number, task: string): HistoryItem => ({
    ...item(position),
    kind: 'mcpToolCall',
    work: {
      title: text(`call-${position}:title`, 'bytebite-code.delegate'),
      status: 'succeeded',
      output: text(`call-${position}:output`, JSON.stringify({ task_id: task })),
      outputDroppedBytes: 0,
      changeCount: 0,
      delegatedTaskId: task,
      action: { kind: 'mcp', target: 'bytebite-code.delegate' }
    }
  })
  const child = (position: number, task: string): HistoryItem => ({
    ...item(position),
    kind: 'subagent',
    completed: false,
    work: null,
    subagent: {
      origin: 'delegated',
      taskId: task,
      childSessionId: `${task}-session`,
      providerInstance: 'default',
      provider: 'OpenCode',
      state: 'running',
      title: `Audit ${task}`,
      background: false,
      startedAtMs: Date.now() - 60_000,
      unreported: []
    }
  })
  const tasks = ['a', 'b', 'c', 'd', 'e']
  const workItems = [
    item(1),
    ...tasks.flatMap((task, index) => [delegateCall(2 + 2 * index, task), child(3 + 2 * index, task)])
  ]
  const turn = await openTurn({ total: 2, workItems })
  try {
    for (let arrival = 0; arrival < tasks.length * 2; arrival++) {
      await turn.grow(1)
      await turn.settle(8)
    }
    for (let poke = 0; poke < 3; poke++) await turn.inspect()
    const groups = turn.container.querySelectorAll('[data-slot="child-work-group"]')
    assert.equal(groups.length, 1, 'the children share one header')
    assert.equal(
      groups[0]!.querySelectorAll('[data-slot="child-work-row"]').length,
      tasks.length,
      'every child keeps its line'
    )
    assert.equal(turn.container.querySelectorAll('[data-item-id^="item-"]').length, 1, 'no delegate call reappears')
    assert.deepEqual(turn.repeated(), [], 'no page is read again')
  } finally {
    await turn.close()
  }
})

test('a gap in view loads without reader input and the view keeps following', async () => {
  // Two resident pages with 341 unread calls between them; opened, the run shows both and the gap.
  const turn = await openTurn({
    total: 351,
    resident: [
      { kind: 'before', cursor: 'before:4' },
      { kind: 'after', cursor: 'after:345' }
    ]
  })
  try {
    await turn.expand()
    assert.ok(turn.readsOf('after').includes('after:4'), 'the gap is read from the side in view')
    assert.deepEqual(turn.repeated(), [])
    assert.deepEqual(
      turn.inView().map((row) => row.part),
      parts(350).slice(-10),
      'the latest calls follow on from the calls before them'
    )
    assert.ok(turn.atEnd(), 'an automatic read does not switch following off')
    await turn.grow(1)
    await turn.settle()
    assert.ok(turn.readsOf('after').includes('after:351'), 'the next live call still loads by following')
  } finally {
    await turn.close()
  }
})

test('a settled run fills the gap between its pages once opened', async () => {
  const turn = await openTurn({
    total: 351,
    settled: true,
    resident: [
      { kind: 'before', cursor: 'before:4' },
      { kind: 'after', cursor: 'after:345' }
    ]
  })
  try {
    assert.deepEqual(turn.reads, [], 'nothing is read while the run is folded')
    await turn.expand()
    assert.deepEqual(turn.repeated(), [])
    assert.deepEqual(
      turn.inView().map((row) => row.part),
      parts(350).slice(-10),
      'the calls before the latest page are read in without reader input'
    )
  } finally {
    await turn.close()
  }
})

test('a gap read that adds nothing is not repeated without the reader', async () => {
  const turn = await openTurn({
    total: 351,
    resident: [
      { kind: 'before', cursor: 'before:4' },
      { kind: 'after', cursor: 'after:345' }
    ],
    empty: [3, 346]
  })
  try {
    await turn.expand()
    for (let poke = 0; poke < 4; poke++) await turn.inspect()
    assert.deepEqual(turn.reads, [{ kind: 'after', cursor: 'after:4' }], 'one read, not a loop')
  } finally {
    await turn.close()
  }
})

test('a page read just below the view stays resident while it is within reach', async () => {
  // A settled run with its first and latest pages resident: opened at the latest calls, the reader
  // scrolls up to the first call, which releases the pages below, and then back down toward them.
  // Each page is read when it comes within the read distance and kept while it stays there (GEN-165).
  const turn = await openTurn({
    total: 351,
    settled: true,
    resident: [{ kind: 'first' }, { kind: 'after', cursor: 'after:345' }]
  })
  /** Scrolls in steps until the call is in view; returns the reads on the way. */
  const scrollUntil = async (delta: number, name: string) => {
    const from = turn.reads.length
    for (let step = 0; step < 300 && !turn.inView().some((row) => row.part === name); step++) {
      await turn.scrollBy(delta)
      await turn.settle(4)
    }
    return {
      reached: turn.inView().some((row) => row.part === name),
      reads: turn.reads.slice(from).map((read) => JSON.stringify(read))
    }
  }
  try {
    await turn.expand()
    const up = await scrollUntil(-VIEW, part(0))
    assert.ok(!turn.resident().includes(150), 'the pages below the first ones are released')
    const down = await scrollUntil(ROW, part(150))
    assert.equal(new Set(down.reads).size, down.reads.length, `each page below is read once: ${down.reads}`)
    assert.ok(down.reached && down.reads.length, 'the released pages are read again on the way down')
    assert.equal(new Set(up.reads).size, up.reads.length, `each page above is read once: ${up.reads}`)
    assert.ok(up.reached)
  } finally {
    await turn.close()
  }
})

test('tool runs on either side of an unread reply keep distinct identities when it loads', async (t) => {
  const errors = t.mock.method(console, 'error', () => {})
  const turn = await openTurn({
    total: 110,
    settled: true,
    separator: 50,
    resident: [
      { kind: 'before', cursor: 'before:4' },
      { kind: 'after', cursor: 'after:104' }
    ]
  })
  try {
    assert.ok(!turn.resident().includes(50), 'the separator starts outside both retained ranges')
    const before = turn.headers()
    await turn.load({ kind: 'after', cursor: 'after:4' })
    assert.ok(turn.resident().includes(50), 'the gap read reveals the assistant reply')
    const after = turn.headers()
    assert.equal(after.length, 2, 'the loaded reply separates the two runs')
    const keyWarnings = errors.mock.calls
      .map(({ arguments: args }) => args.map(String).join(' '))
      .filter((message) => /same key/i.test(message))
    assert.deepEqual(
      { before: before.length, stable: after.map((header, index) => header === before[index]), keyWarnings },
      { before: 2, stable: [true, true], keyWarnings: [] }
    )
  } finally {
    await turn.close()
  }
})
