import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { providerRemovedReasons, type SessionSummary } from '../src/generated/contracts'
import { createSystemClock } from '../src/lib/clock'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

// GEN-258, GEN-290: the row shows only what needs attention, as its state's icon alone.
test('a row shows its state as an icon without an age, and a read Done or Failed drops its mark 30 seconds after reading', async (t) => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionRow } = await import('../src/components/session-list/session-row')

    const finishedAt = 1_000_000
    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: finishedAt })
    const rawClock = createSystemClock()
    let listening = 0
    let minuteSubscriptions = 0
    const clock = {
      ...rawClock,
      subscribe(listener: () => void) {
        listening++
        const stop = rawClock.subscribe(listener)
        return () => {
          listening--
          stop()
        }
      },
      subscribeMinute(listener: () => void) {
        minuteSubscriptions++
        return rawClock.subscribeMinute!(listener)
      }
    }
    const base = { childCount: 0, model: 'Codex', provider: { name: 'Codex', mark: 'codex' as const } }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const mark = (title: string) =>
      container.querySelector(`[data-session-title="${title}"] [data-slot="session-state-icon"]`)?.textContent
    // The failed Session is opened later: its unread mark clears and the controller records when.
    const render = (opened?: number) =>
      React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            {(
              [
                ['idle', 'idle', false],
                ['working', 'working', false],
                ['waiting', 'needs-answer', false],
                ['read done', 'done', false],
                ['unread done', 'done', true],
                ['failed', 'failed', opened === undefined]
              ] as const
            ).map(([title, state, unread]) => (
              <div key={title} data-session-title={title}>
                <SessionRow
                  session={{
                    ...base,
                    title,
                    state,
                    unread,
                    lastActivityAtMs: finishedAt,
                    ...(title === 'failed' && opened !== undefined ? { readAtMs: opened } : {})
                  }}
                />
              </div>
            ))}
          </PresentationClock.Provider>
        )
      )
    try {
      await render()
      assert.equal(listening, 1, 'only the read Done waits for its mark to fade')
      assert.equal(minuteSubscriptions, 0, 'no row displays an age')
      assert.equal(mark('working'), 'Working')
      assert.equal(mark('waiting'), 'Needs answer')
      assert.equal(mark('read done'), 'Done', 'a Done read when it finished keeps its mark for a while')
      assert.equal(mark('failed'), 'Failed')
      assert.doesNotMatch(container.textContent!, /\bnow\b|\b\d+[mhd]\b/, 'no row shows an age')

      await React.act(async () => t.mock.timers.tick(30_000))
      assert.equal(mark('read done'), undefined, 'a read Done drops its mark 30 seconds after it finished')
      assert.equal(mark('unread done'), 'Done', 'an unread Done keeps its mark')
      assert.equal(listening, 0, 'idle rows and faded marks no longer wake the clock')
      assert.equal(mark('failed'), 'Failed', 'an unread Failed keeps its mark')

      // Opened now: the failure stays marked for 30 seconds from the reading, not from its finish.
      await render(Date.now())
      await React.act(async () => t.mock.timers.tick(29_000))
      assert.equal(mark('failed'), 'Failed')
      await React.act(async () => t.mock.timers.tick(1_000))
      assert.equal(mark('failed'), undefined, 'a read Failed drops its mark 30 seconds after it was read')
      assert.equal(mark('waiting'), 'Needs answer', 'a Session still waiting keeps its mark, read or not')
      assert.equal(mark('working'), 'Working')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})

// Owner, 2026-12-03: a window bar tab ends with its Session's state, by the sidebar row's rules.
test('a tab shows its Session state as the sidebar row does, and a read Done drops its mark 30 seconds after reading', async (t) => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['MutationObserver', window.MutationObserver],
    ['Element', window.Element],
    ['Node', window.Node],
    ['DOMRect', window.DOMRect],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionTabStrip } = await import('../src/components/session-tabs/session-tab-strip')
    const { sessionTabs } = await import('../src/screens/session-list-mapping')
    const { sessionSummary } = (await import(
      new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
    )) as { sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary }

    const finishedAt = 1_000_000
    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: finishedAt })
    const clock = createSystemClock()
    const sessions = [
      sessionSummary('working', { latestTurnStatus: 'working', lastActivityAtMs: finishedAt }),
      sessionSummary('tasks', { lastActivityAtMs: finishedAt - 60_000 }),
      sessionSummary('preview', { lastActivityAtMs: finishedAt }),
      sessionSummary('asking', { pendingRequests: 1, pendingQuestions: 1, lastActivityAtMs: finishedAt }),
      sessionSummary('read', { lastActivityAtMs: finishedAt - 60_000 }),
      sessionSummary('unread', { unread: true, lastActivityAtMs: finishedAt - 60_000 })
    ]
    // The current tab's Session was read just now; the one whose agents still run has them still.
    const { tabs } = sessionTabs(
      sessions.map((session) => session.id),
      sessions,
      undefined,
      {
        backgroundTaskSessions: new Map([
          ['tasks', { hasAgent: true, hasCommand: false }],
          ['preview', { hasAgent: false, hasCommand: true }]
        ]),
        readAtMs: { read: finishedAt }
      }
    )
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const mark = (id: string) =>
      container.querySelector(`[data-tab-id="${id}"] [data-slot="session-state-icon"]`)?.textContent
    try {
      await React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <TooltipProvider>
              <SessionTabStrip
                tabs={tabs}
                currentId="read"
                onSelect={() => {}}
                onClose={() => {}}
                onNewTab={() => {}}
              />
            </TooltipProvider>
          </PresentationClock.Provider>
        )
      )
      assert.equal(mark('working'), 'Working')
      assert.equal(mark('tasks'), 'Working', 'agents keep a Session at work after its Turn (GEN-319)')
      assert.equal(mark('asking'), 'Needs answer')
      assert.equal(mark('read'), 'Done', 'the current tab keeps its Done mark for a while after it was read')
      assert.equal(mark('unread'), 'Done')
      assert.equal(mark('preview'), 'Done')

      await React.act(async () => t.mock.timers.tick(30_000))
      assert.equal(mark('preview'), 'Background tasks running')
      assert.equal(mark('read'), undefined, 'a read Done drops its mark 30 seconds after it was read')
      assert.equal(mark('unread'), 'Done', 'an unread Done keeps its mark')
      assert.equal(mark('working'), 'Working')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})

// GEN-245: a held queue (after Stop, a failure or a restart, D-51) waits for the user's Resume, so
// its Session must not read as idle or done on its row or its tab.
test('a held queue with messages shows Queue paused on the row and the tab, read or not, until Resume', async (t) => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['MutationObserver', window.MutationObserver],
    ['Element', window.Element],
    ['Node', window.Node],
    ['DOMRect', window.DOMRect],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { SessionRow } = await import('../src/components/session-list/session-row')
    const { SessionTabStrip } = await import('../src/components/session-tabs/session-tab-strip')
    const { sessionRow, sessionTabs } = await import('../src/screens/session-list-mapping')
    const { sessionSummary } = (await import(
      new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
    )) as { sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary }

    const finishedAt = 1_000_000
    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: finishedAt })
    const clock = createSystemClock()
    const entry = (id: string) => ({
      id,
      text: `queued ${id}`,
      modelSelection: { provider: 'Codex', model: 'example-model', effort: null },
      runtimeMode: 'default',
      workModes: null
    })
    const held = { entries: [entry('a'), entry('b')], paused: true, pauseReason: 'Stopped by you.' }
    const resumed = { ...held, paused: false }
    // Read when it settled: a Done or Failed mark would fade 30 seconds later; a held queue's does not.
    const summaries = (queue: SessionSummary['queue']) => [
      sessionSummary('blocked', {
        continuationUnavailableReason: 'Read-only import.',
        lastActivityAtMs: finishedAt
      }),
      sessionSummary('provider-removed', {
        continuationUnavailableReason: providerRemovedReasons[0],
        lastActivityAtMs: finishedAt
      }),
      sessionSummary('stopped', { queue, lastActivityAtMs: finishedAt }),
      sessionSummary('unread-failure', {
        queue,
        unread: true,
        latestTurnStatus: 'failed',
        lastActivityAtMs: finishedAt
      }),
      sessionSummary('failed', { queue, latestTurnStatus: 'failed', lastActivityAtMs: finishedAt }),
      sessionSummary('tasks', { queue, lastActivityAtMs: finishedAt }),
      sessionSummary('interrupted', { queue, latestTurnStatus: 'interrupted', lastActivityAtMs: finishedAt }),
      sessionSummary('working', { queue, latestTurnStatus: 'stopping', lastActivityAtMs: finishedAt }),
      sessionSummary('asking', { queue, pendingRequests: 1, lastActivityAtMs: finishedAt }),
      sessionSummary('emptied', {
        queue: { entries: [], paused: true, pauseReason: null },
        lastActivityAtMs: finishedAt
      })
    ]
    const background = new Map([['tasks', { hasAgent: true, hasCommand: false }]])
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const render = (queue: SessionSummary['queue']) => {
      const sessions = summaries(queue)
      const { tabs } = sessionTabs(
        sessions.map((session) => session.id),
        sessions,
        undefined,
        { backgroundTaskSessions: background }
      )
      return React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <TooltipProvider>
              {sessions.map((session) => (
                <div key={session.id} data-row={session.id}>
                  <SessionRow session={sessionRow(session, background.get(session.id))} />
                </div>
              ))}
              <SessionTabStrip tabs={tabs} onSelect={() => {}} onClose={() => {}} onNewTab={() => {}} />
            </TooltipProvider>
          </PresentationClock.Provider>
        )
      )
    }
    const mark = (selector: string) =>
      container.querySelector(`${selector} [data-slot="session-state-icon"]`)?.textContent
    const marks = (id: string) => [mark(`[data-row="${id}"]`), mark(`[data-tab-id="${id}"]`)]
    try {
      await render(held)
      for (const id of ['stopped', 'tasks', 'interrupted'])
        assert.deepEqual(marks(id), ['Queue paused', 'Queue paused'], `${id}: its held messages wait for Resume`)
      assert.deepEqual(marks('unread-failure'), ['Failed', 'Failed'], 'the unread failure is the news')
      assert.deepEqual(
        marks('failed'),
        ['Queue paused', 'Queue paused'],
        'after reading the error the queue still waits'
      )
      assert.deepEqual(marks('working'), ['Working', 'Working'], 'a Turn still at work ranks above the held queue')
      assert.deepEqual(marks('asking'), ['Needs approval', 'Needs approval'], 'a waiting Request ranks above it too')
      assert.deepEqual(marks('emptied'), ['Done', 'Done'], 'a pause with nothing queued holds nothing')

      await React.act(async () => t.mock.timers.tick(60_000))
      assert.deepEqual(marks('stopped'), ['Queue paused', 'Queue paused'], 'the mark lasts, read or not')

      // Resume: the queue no longer holds, and each Session shows its own state again.
      await render(resumed)
      assert.deepEqual(marks('failed'), [undefined, undefined], 'a read failure has faded by now')
      assert.deepEqual(marks('blocked'), ['Error', 'Error'], 'a Session that cannot continue still needs attention')
      assert.deepEqual(marks('provider-removed'), [undefined, undefined], 'removing its provider is not a fault')
      assert.deepEqual(marks('tasks'), ['Working', 'Working'])
      assert.deepEqual(marks('stopped'), [undefined, undefined])
      assert.deepEqual(marks('interrupted'), [undefined, undefined])
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})

test('an empty background activity record does not keep a read session listed', async () => {
  const { keepsListed } = await import('../src/screens/session-list-mapping')
  const { sessionSummary } = (await import(
    new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
  )) as { sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary }
  const session = sessionSummary('read', { latestTurnStatus: 'completed', unread: false })
  assert.equal(keepsListed(session, { hasAgent: false, hasCommand: false }), false)
  assert.equal(keepsListed(session, { hasAgent: false, hasCommand: true }), true)
})

test('presentation clocks pause while hidden and resume together across midnight without replaying missed ticks', (t) => {
  const page = new JSDOM('', { pretendToBeVisual: true })
  t.after(() => page.window.close())
  const { document } = page.window
  const change = (state: DocumentVisibilityState) => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, value: state })
    document.dispatchEvent(new page.window.Event('visibilitychange'))
  }
  const start = new Date(2026, 0, 1, 23, 59, 30).getTime()
  t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: start })
  const clock = createSystemClock(document)
  const ticks: number[][] = []
  const read = () => ticks.push([clock.getSnapshot!(), clock.getMinuteSnapshot!()])
  const stopSeconds = clock.subscribe(read)
  const stopMinutes = clock.subscribeMinute!(read)
  assert.equal(document.hasFocus(), false)
  t.mock.timers.tick(1000)
  assert.deepEqual(ticks, [[start + 1000, start]], 'a visible window still ticks without focus')
  change('hidden')
  t.mock.timers.tick(60_000)
  assert.equal(ticks.length, 1)
  assert.equal(clock.now(), start + 61_000, 'deadlines use wall time while presentation is paused')
  change('visible')
  change('visible')
  assert.deepEqual(ticks.slice(1), [[start + 61_000, start + 61_000]])
  stopSeconds()
  change('hidden')
  const stopLate = clock.subscribe(read)
  t.mock.timers.tick(2000)
  assert.equal(ticks.length, 2)
  change('visible')
  assert.deepEqual(ticks.at(-1), [start + 63_000, start + 63_000])
  t.mock.timers.tick(1000)
  assert.equal(ticks.length, 4)
  stopLate()
  stopMinutes()
  change('hidden')
  change('visible')
  t.mock.timers.tick(60_000)
  assert.equal(ticks.length, 4)
})
