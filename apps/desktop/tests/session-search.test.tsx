import { strict as assert } from 'node:assert'
import { test } from 'node:test'
import { JSDOM } from 'jsdom'
import * as React from 'react'
import type { SessionController } from '@/app/session-controller'
import type { Command, CommandReceipt, EngineUpdate, HistoryItem, HistoryWindow, Snapshot } from '@/generated/contracts'
import { findRange } from '@/components/session-search/find-range'
import type { FindNavigation } from '@/lib/find-navigation'

test('Find skips code newlines, hard breaks, image fallbacks and copy controls but keeps soft breaks and file links', () => {
  const dom = new JSDOM(
    '<article><div data-slot="chat-code-block"><span>alpha beta</span><pre>alpha\nbeta\nalpha  beta</pre></div>' +
      '<p>alpha<br>beta</p><p>alpha<span data-slot="chat-image-fallback">alpha beta</span>beta</p>' +
      '<p>alpha\n<button data-slot="chat-file-link">beta</button></p></article>'
  )
  try {
    const body = dom.window.document.querySelector('article')!
    assert.equal(findRange(body, 'alpha beta', 0)?.toString(), 'alpha  beta')
    assert.equal(findRange(body, 'alpha beta', 1)?.toString(), 'alpha\nbeta')
    assert.equal(findRange(body, 'alpha beta', 2), undefined)
    assert.equal(findRange(body, 'alphabeta', 0), undefined)
  } finally {
    dom.window.close()
  }
})

test('Find maps the requested occurrence across inline markup and skips controls and block breaks', () => {
  const dom = new JSDOM(
    "<article><p>🙂can’t <b>read</b> (a)</p><button>can’t read (a)</button><p>can't <em>read</em> (a)</p><p>café</p></article>"
  )
  try {
    const body = dom.window.document.querySelector('article')!
    const first = findRange(body, "CAN'T read (a)", 0)
    assert.equal(first?.toString(), 'can’t read (a)')
    assert.equal(first?.startOffset, 2)
    assert.equal(findRange(body, 'can’t read (a)', 1)?.toString(), "can't read (a)")
    assert.equal(findRange(body, 'can’t read (a)', 2), undefined)
    assert.equal(findRange(body, '(a) café', 0), undefined)
    assert.equal(findRange(body, 'cafe', 0), undefined)
    assert.equal(findRange(body, 'café', 0)?.toString(), 'café')
  } finally {
    dom.window.close()
  }
})

type ReadCall = { name: string; args: { window?: HistoryWindow } }
type ScriptedEngine = {
  snapshot: Snapshot
  addSession(id: string, options?: { turns?: number }): void
  decide(command: Command): string | Partial<CommandReceipt> | undefined
  handlers: Map<string, () => unknown>
  fail(name: string, error: unknown): () => void
  hold(match: (call: ReadCall) => boolean): { release(): void }
  callsOf(name: string): ReadCall[]
  emit(update: EngineUpdate): void
}
type Harness = {
  ScriptedEngine: new () => ScriptedEngine
  openRealController(engine: ScriptedEngine): Promise<{ controller: SessionController; close(): void }>
  readError(kind: 'readUnavailable' | 'entityNotFound', message: string, sessionId: string, entityId?: string): unknown
  historyItem(
    sessionId: string,
    turnId: string,
    itemId: string,
    position: number,
    patch: Partial<HistoryItem>
  ): HistoryItem
  settle(): Promise<void>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

async function mountSearch() {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { pretendToBeVisual: true })
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries({
    window: dom.window,
    document: dom.window.document,
    navigator: dom.window.navigator,
    Element: dom.window.Element,
    MutationObserver: dom.window.MutationObserver,
    CSS: { escape: (id: string) => id },
    IS_REACT_ACT_ENVIRONMENT: true
  })) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, value })
  }
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(document.getElementById('root')!)
  return {
    dom,
    root,
    async close() {
      await React.act(() => root.unmount())
      for (const [name, descriptor] of previous) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      dom.window.close()
    }
  }
}

test('Search keeps the palette open when reselecting the active Session fails', async (t) => {
  const { ScriptedEngine, openRealController, readError, settle } = (await import(harnessUrl)) as Harness
  const { useSessionSearch } = await import('@/app/use-session-search')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active')
  const app = await openRealController(engine)
  try {
    const { controller } = app
    const recover = engine.fail('read_session_history', readError('readUnavailable', 'History is busy', 'active'))
    await controller.select('active')
    await settle()
    assert.equal(controller.read().historyRead?.error, 'History is busy')
    recover()
    engine.handlers.set('search_sessions', () => ({
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      query: '',
      sessions: [{ sessionId: 'active', title: 'Active', titleMatches: [], recentAtMs: 0 }],
      messages: []
    }))
    const picks = new Map<string, string>()
    let closes = 0
    function PaletteHarness() {
      const search = useSessionSearch({
        controller,
        source: controller.source.sessionSearch!,
        onClose: () => closes++,
        onFind: () => assert.fail('A title must open without Find'),
        picks
      })
      return (
        <>
          <button disabled={!search.result || search.failed} onClick={() => void search.open('active')}>
            Open
          </button>
          {search.failed && <button onClick={() => search.reset('')}>Retry</button>}
        </>
      )
    }
    t.mock.timers.enable({ apis: ['setTimeout'] })
    await React.act(() => ui.root.render(<PaletteHarness />))
    const load = () => React.act(async () => t.mock.timers.tick(1))
    const open = () =>
      React.act(async () => {
        document.querySelector('button')!.click()
        await settle()
      })
    const retry = () =>
      React.act(() => {
        const button = [...document.querySelectorAll('button')].find((button) => button.textContent === 'Retry')
        assert.ok(button)
        button.click()
      })
    await load()
    assert.equal(document.querySelector('button')!.disabled, false)
    engine.decide = () => 'Selection refused'
    await open()
    assert.equal(closes, 0)
    assert.match(document.body.textContent!, /Retry/)

    engine.decide = () => undefined
    const connection = t.mock.method(controller.connection, 'select', async () => {
      throw new Error('Switch failed')
    })
    await retry()
    await load()
    await open()
    assert.equal(closes, 0)
    assert.match(document.body.textContent!, /Retry/)

    connection.mock.restore()
    await retry()
    await load()
    await open()
    assert.equal(closes, 1)
  } finally {
    app.close()
    await ui.close()
  }
})

test('Find restores navigation to the same occurrence after a failed live refresh', async (t) => {
  const { ScriptedEngine, openRealController, historyItem, settle } = (await import(harnessUrl)) as Harness
  const { useSessionFind } = await import('@/app/use-session-find')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active')
  const app = await openRealController(engine)
  try {
    const { controller } = app
    await controller.select('active')
    await settle()
    const turnId = 'active-t1'
    const item = historyItem('active', turnId, 'match', 1, { kind: 'assistantMessage' })
    const hit = {
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      sessionId: 'active',
      query: 'reply',
      totalMatches: 1,
      target: { turnId, position: { itemId: item.id, occurrence: 0 }, index: 0, textRef: item.text.textRef }
    }
    let fail = false
    engine.handlers.set('find_in_session', () => {
      if (fail) throw new Error('Read failed')
      return hit
    })
    const opening = { sessionId: 'active', hit, close() {} }
    function FindHarness() {
      const view = React.useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
      const find = useSessionFind(controller, view, opening)
      return (
        <>
          <output>
            {find.bar?.view.kind}/{find.navigation?.itemId ?? 'none'}
          </output>
          <button onClick={() => find.navigation?.finish()}>Destination unavailable</button>
        </>
      )
    }
    t.mock.timers.enable({ apis: ['setTimeout'] })
    await React.act(() => ui.root.render(<FindHarness />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(document.querySelector('output')?.textContent, 'ready/match')

    const refresh = async () => {
      await React.act(async () => {
        engine.emit({ kind: 'itemChanged', sessionId: 'active', item })
        await settle()
      })
      await React.act(async () => t.mock.timers.tick(250))
    }
    fail = true
    await refresh()
    assert.equal(document.querySelector('output')?.textContent, 'error/none')
    fail = false
    await refresh()
    assert.equal(document.querySelector('output')?.textContent, 'ready/match')
    await React.act(() => document.querySelector('button')!.click())
    assert.equal(document.querySelector('output')?.textContent, 'missing/none')
    await refresh()
    assert.equal(document.querySelector('output')?.textContent, 'ready/match')
  } finally {
    app.close()
    await ui.close()
  }
})

test('hidden Find defers live refreshes until the window is visible again', async (t) => {
  const { ScriptedEngine, openRealController, historyItem, settle } = (await import(harnessUrl)) as Harness
  const { useSessionFind } = await import('@/app/use-session-find')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active')
  const app = await openRealController(engine)
  try {
    const { controller } = app
    await controller.select('active')
    await settle()
    const turnId = 'active-t1'
    const item = historyItem('active', turnId, 'match', 1, { kind: 'assistantMessage' })
    let hidden = false
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })
    const results = (total: number) => ({
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      sessionId: 'active',
      query: 'reply',
      totalMatches: total,
      target: {
        turnId,
        position: { itemId: item.id, occurrence: 0 },
        index: 0,
        textRef: item.text.textRef
      }
    })
    let finds = 0
    engine.handlers.set('find_in_session', () => results(++finds))
    const opening = { sessionId: 'active', hit: results(1), close() {} }
    function FindHarness() {
      const view = React.useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
      const find = useSessionFind(controller, view, opening)
      return (
        <output>
          {find.bar?.view.kind === 'ready' ? `${find.bar.view.current}/${find.bar.view.total}` : find.bar?.view.kind}
        </output>
      )
    }
    t.mock.timers.enable({ apis: ['setTimeout'] })
    await React.act(() => ui.root.render(<FindHarness />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(finds, 1)
    assert.equal(document.querySelector('output')?.textContent, '1/1')
    await React.act(async () => {
      hidden = true
      document.dispatchEvent(new window.Event('visibilitychange'))
    })
    await React.act(async () => {
      engine.emit({ kind: 'itemChanged', sessionId: 'active', item })
      await settle()
    })
    await React.act(async () => t.mock.timers.tick(1_000))
    assert.equal(finds, 1, 'a hidden Find does not call the engine')
    assert.equal(document.querySelector('output')?.textContent, '1/1')
    await React.act(async () => {
      hidden = false
      document.dispatchEvent(new window.Event('visibilitychange'))
    })
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(finds, 2, 'returning to the window refreshes once')
    assert.equal(document.querySelector('output')?.textContent, '1/2')
  } finally {
    app.close()
    await ui.close()
  }
})

test('Find still reveals an occurrence when the message body loads after five seconds', async (t) => {
  const { useFindHighlight } = await import('@/components/session-search/find-highlight')
  const ui = await mountSearch()
  try {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    Object.defineProperty(ui.dom.window.Range.prototype, 'getClientRects', { value: () => [{}] })
    Object.defineProperty(document, 'hidden', { value: true })
    const outcomes: (boolean | 'error' | undefined)[] = []
    const target = {
      turnId: 'turn',
      itemId: 'reply',
      query: 'needle',
      occurrence: 0,
      textRevision: 'match',
      sequence: 5,
      finish: (found?: boolean | 'error') => {
        outcomes.push(found)
      },
      cancel() {}
    }
    let revealed: string | undefined
    const reveal = (range: Range) => {
      revealed = range.toString()
    }
    function Transcript({ loaded }: { loaded: boolean }) {
      const scroller = React.useRef<HTMLDivElement>(null)
      useFindHighlight(scroller, target, target, reveal)
      return (
        <div ref={scroller} data-turn-id="outer">
          <div data-turn-id="turn">
            <div data-item-id="reply">
              <span hidden data-find-body={loaded ? 'ready' : 'pending'} data-find-revision="match" />
              {loaded && <p data-slot="chat-markdown">A needle here.</p>}
            </div>
          </div>
        </div>
      )
    }
    await React.act(() => ui.root.render(<Transcript loaded={false} />))
    await React.act(async () => t.mock.timers.tick(6_000))
    assert.deepEqual(outcomes, [])
    await React.act(() => ui.root.render(<Transcript loaded />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(revealed, 'needle')
    assert.deepEqual(outcomes, [true])
  } finally {
    await ui.close()
  }
})

test('settled Find highlighting does not repaint while the window is hidden', async (t) => {
  const { useFindHighlight } = await import('@/components/session-search/find-highlight')
  const ui = await mountSearch()
  const previousHighlight = Object.getOwnPropertyDescriptor(globalThis, 'Highlight')
  const painted: unknown[] = []
  try {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    Object.defineProperty(document, 'hidden', { value: true })
    Object.defineProperty(ui.dom.window.Range.prototype, 'getClientRects', { value: () => [{}] })
    const css = (globalThis as unknown as { CSS: object }).CSS
    Object.defineProperty(css, 'highlights', {
      configurable: true,
      value: {
        set: (_name: string, range: unknown) => painted.push(range),
        delete() {}
      }
    })
    Object.defineProperty(globalThis, 'Highlight', {
      configurable: true,
      value: class {
        constructor() {}
      }
    })
    let finishes = 0
    const target: FindNavigation = {
      turnId: 'turn',
      itemId: 'reply',
      query: 'needle',
      occurrence: 0,
      textRevision: 'match',
      sequence: 5,
      finish() {
        finishes++
        return true
      },
      cancel() {}
    }
    const reveal = () => {}
    function Transcript({ text }: { text: string }) {
      const scroller = React.useRef<HTMLDivElement>(null)
      useFindHighlight(scroller, target, target, reveal)
      return (
        <div ref={scroller} data-turn-id="outer">
          <div data-turn-id="turn">
            <div data-item-id="reply">
              <span hidden data-find-body="ready" data-find-revision="match" />
              <p data-slot="chat-markdown">{text}</p>
            </div>
          </div>
        </div>
      )
    }
    await React.act(() => ui.root.render(<Transcript text="A needle here." />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(finishes, 1)
    assert.equal(painted.length, 1)
    await React.act(() => ui.root.render(<Transcript text="A needle later." />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(painted.length, 1, 'a settled hidden highlight does not paint on later text')
  } finally {
    if (previousHighlight) Object.defineProperty(globalThis, 'Highlight', previousHighlight)
    else Reflect.deleteProperty(globalThis, 'Highlight')
    await ui.close()
  }
})

for (const failure of ['missing', 'error'] as const) {
  test(`Find releases navigation when the rendered body is ${failure}`, async (t) => {
    const { useFindHighlight } = await import('@/components/session-search/find-highlight')
    const ui = await mountSearch()
    try {
      t.mock.timers.enable({ apis: ['setTimeout'] })
      Object.defineProperty(document, 'hidden', { value: true })
      const outcomes: (boolean | 'error' | undefined)[] = []
      const navigation: FindNavigation = {
        turnId: 'turn',
        itemId: 'reply',
        query: 'needle',
        occurrence: 0,
        textRevision: 'current',
        sequence: 5,
        finish(found) {
          outcomes.push(found)
        },
        cancel() {}
      }
      function Transcript({ state }: { state: 'old' | 'paced' | 'settled' }) {
        const scroller = React.useRef<HTMLDivElement>(null)
        useFindHighlight(scroller, navigation, navigation, () => assert.fail('No occurrence to reveal'))
        return (
          <div ref={scroller} data-turn-id="turn">
            <div data-item-id="reply">
              <span
                hidden
                data-find-body={state === 'settled' && failure === 'error' ? 'failed' : 'ready'}
                data-find-revision={state === 'old' ? 'old' : 'current'}
                data-find-sequence={state === 'old' ? '4' : '5'}
              />
              <div data-reply-pacing={state === 'paced' || undefined}>
                <p data-slot="chat-markdown">The target is absent.</p>
              </div>
            </div>
          </div>
        )
      }
      const render = async (state: 'old' | 'paced' | 'settled') => {
        await React.act(() => ui.root.render(<Transcript state={state} />))
        await React.act(async () => t.mock.timers.tick(1))
      }
      await render('old')
      await render('paced')
      assert.deepEqual(outcomes, [])
      await render('settled')
      assert.deepEqual(outcomes, [failure === 'error' ? 'error' : false])
    } finally {
      await ui.close()
    }
  })
}

test('A wheel gesture leaves an in-flight Find reveal behind at the current scroll position', async (t) => {
  const { SessionView } = await import('@/components/session-view/session-view')
  const ui = await mountSearch()
  const restoreResizeObserver = Object.getOwnPropertyDescriptor(globalThis, 'ResizeObserver')
  Object.defineProperty(globalThis, 'ResizeObserver', {
    configurable: true,
    value: class {
      observe() {}
      disconnect() {}
    }
  })
  try {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    Object.defineProperty(document, 'hidden', { value: true })
    Object.defineProperty(ui.dom.window.Range.prototype, 'getClientRects', { value: () => [{}] })
    Object.defineProperty(ui.dom.window.Range.prototype, 'getBoundingClientRect', {
      value: () => new ui.dom.window.DOMRect(0, 300, 10, 10)
    })
    let cancelled = 0
    const match = { turnId: 'turn', itemId: 'reply', query: 'needle', occurrence: 0 }
    function Transcript({ loaded }: { loaded: boolean }) {
      const [cancelledFind, setCancelledFind] = React.useState(false)
      const cancel = () => {
        cancelled++
        setCancelledFind(true)
      }
      const navigation: FindNavigation = {
        ...match,
        sequence: 5,
        textRevision: 'current',
        finish() {
          assert.fail('A cancelled Find must not finish')
        },
        cancel
      }
      return (
        <SessionView
          match={match}
          history={{
            task: cancelledFind ? undefined : navigation,
            readyTurnId: 'turn',
            cancelFind: cancelledFind ? undefined : cancel,
            firstVisiblePosition: 0,
            hasOlder: false,
            loading: false,
            onLoad() {}
          }}
          timeline={
            <div data-turn-id="turn">
              <div data-item-id="reply">
                <span hidden data-find-body={loaded ? 'ready' : 'pending'} data-find-revision="current" />
                {loaded && <p data-slot="chat-markdown">A needle here.</p>}
              </div>
            </div>
          }
          composer={null}
        />
      )
    }
    await React.act(() => ui.root.render(<Transcript loaded={false} />))
    const scroller = document.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    await React.act(() => {
      scroller.dispatchEvent(new ui.dom.window.WheelEvent('wheel', { deltaY: 20, bubbles: true }))
    })
    assert.equal(cancelled, 1)
    await React.act(() => ui.root.render(<Transcript loaded />))
    await React.act(async () => t.mock.timers.tick(1))
    assert.equal(scroller.scrollTop, 0)
  } finally {
    await ui.close()
    if (restoreResizeObserver) Object.defineProperty(globalThis, 'ResizeObserver', restoreResizeObserver)
    else Reflect.deleteProperty(globalThis, 'ResizeObserver')
  }
})

test('Jump to latest cancels a pending Find reveal and discards the late history page', async () => {
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const { useSessionPaging } = await import('@/screens/use-session-paging')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active', { turns: 8 })
  const app = await openRealController(engine)
  const release = engine.hold(({ name, args }) => name === 'read_session_history' && args.window?.kind === 'around')
  try {
    const { controller } = app
    await controller.select('active')
    await settle()
    const history = controller.read().timeline!
    let latest: boolean | undefined
    function PagingHarness() {
      const [task, setTask] = React.useState<FindNavigation | undefined>(() => ({
        turnId: 'active-t1',
        itemId: 'old-match',
        query: 'reply',
        occurrence: 0,
        textRevision: 'match',
        sequence: 5,
        cancel() {
          setTask(undefined)
        },
        finish() {
          assert.fail('A cancelled Find must not finish')
        }
      }))
      const paging = useSessionPaging(history, controller, task)
      return (
        <button
          onClick={async () => {
            latest = await paging?.onLatest()
          }}
        >
          Jump to latest
        </button>
      )
    }
    await React.act(async () => {
      ui.root.render(<PagingHarness />)
    })
    await React.act(async () => {
      await settle()
    })
    assert.ok(engine.callsOf('read_session_history').some(({ args }) => args.window?.kind === 'around'))
    await React.act(async () => {
      document.querySelector('button')!.click()
      await settle()
    })
    assert.equal(latest, true)
    release.release()
    await React.act(async () => {
      await settle()
    })
    assert.equal(history.turns.entry('active-t1'), undefined)
    assert.equal(history.turns.entries().at(-1)?.id, 'active-t8')
  } finally {
    release.release()
    app.close()
    await ui.close()
  }
})

test('Find distinguishes an unreadable history window from a removed target', async () => {
  const { ScriptedEngine, openRealController, settle, readError } = (await import(harnessUrl)) as Harness
  const { useSessionPaging } = await import('@/screens/use-session-paging')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active', { turns: 8 })
  const app = await openRealController(engine)
  try {
    await app.controller.select('active')
    await settle()
    const history = app.controller.read().timeline!
    const results: unknown[] = []
    function Reader({ task }: { task: FindNavigation }) {
      useSessionPaging(history, app.controller, task)
      return null
    }
    for (const code of ['readUnavailable', 'entityNotFound'] as const) {
      const release = engine.fail(
        'read_session_history',
        readError(code, 'Cannot open this window', 'active', 'active-t1')
      )
      const task: FindNavigation = {
        turnId: 'active-t1',
        itemId: 'old-match',
        query: 'reply',
        occurrence: 0,
        textRevision: 'match',
        sequence: 5,
        cancel() {},
        finish(result) {
          results.push(result)
        }
      }
      await React.act(async () => {
        ui.root.render(<Reader task={task} />)
      })
      await React.act(async () => {
        await settle()
      })
      release()
    }
    assert.deepEqual(results, ['error', false])
  } finally {
    app.close()
    await ui.close()
  }
})
test('a slow message search exposes ranked titles and never lets a late preview replace full results', async (t) => {
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const { useSessionSearch } = await import('@/app/use-session-search')
  const ui = await mountSearch()
  const engine = new ScriptedEngine()
  engine.addSession('active')
  const app = await openRealController(engine)
  t.mock.timers.enable({ apis: ['setTimeout'] })
  try {
    const picks = new Map<string, string>()
    type Results = import('@/generated/contracts').SessionSearchResults
    const full: Array<(value: Results) => void> = []
    const previews: Array<(value: Results) => void> = []
    const source = {
      search: () => new Promise<Results>((resolve) => full.push(resolve)),
      titles: () => new Promise<Results>((resolve) => previews.push(resolve)),
      find: async () => assert.fail('no Find')
    }
    const results = (query: string, title: string): Results => ({
      epoch: engine.snapshot.epoch,
      sequence: engine.snapshot.sequence,
      query,
      sessions: [{ sessionId: 'active', title, titleMatches: [], recentAtMs: 0 }],
      messages: []
    })
    let reset!: (query: string) => void
    function Palette() {
      const search = useSessionSearch({ controller: app.controller, source, picks, onClose() {}, onFind() {} })
      reset = search.reset
      return <output>{search.result?.sessions[0]?.title}</output>
    }
    const tick = (ms: number) =>
      React.act(async () => {
        t.mock.timers.tick(ms)
        await settle()
      })
    await React.act(() => ui.root.render(<Palette />))
    await React.act(() => reset('one'))
    await tick(400)
    assert.equal(full.length, 1)
    assert.equal(previews.length, 1)
    await React.act(async () => {
      previews[0]!(results('one', 'First'))
      await settle()
    })
    assert.equal(document.querySelector('output')?.textContent, 'First')
    await React.act(() => reset('two'))
    await tick(400)
    assert.equal(full.length, 1, 'the second scan waits for the first')
    assert.equal(previews.length, 2, 'the title lookup can pass a pending scan')
    await React.act(async () => {
      full[0]!(results('one', 'Stale'))
      await settle()
    })
    assert.equal(document.querySelector('output')?.textContent, '')
    await React.act(async () => {
      full[1]!(results('two', 'Final'))
      await settle()
    })
    await React.act(async () => {
      previews[1]!(results('two', 'Late'))
      await settle()
    })
    assert.equal(document.querySelector('output')?.textContent, 'Final')
    await React.act(() => reset('fast'))
    await tick(125)
    await React.act(async () => {
      full[2]!(results('fast', 'Fast'))
      await settle()
    })
    await tick(500)
    assert.equal(previews.length, 2, 'warm searches do not ask twice')
  } finally {
    app.close()
    await ui.close()
  }
})
