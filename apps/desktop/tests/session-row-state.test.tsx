import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionSummary } from '../src/generated/contracts'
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
    const clock = createSystemClock()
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
      assert.equal(mark('working'), 'Working')
      assert.equal(mark('waiting'), 'Needs answer')
      assert.equal(mark('read done'), 'Done', 'a Done read when it finished keeps its mark for a while')
      assert.equal(mark('failed'), 'Failed')
      assert.doesNotMatch(container.textContent!, /\bnow\b|\b\d+[mhd]\b/, 'no row shows an age')

      await React.act(async () => t.mock.timers.tick(30_000))
      assert.equal(mark('read done'), undefined, 'a read Done drops its mark 30 seconds after it finished')
      assert.equal(mark('unread done'), 'Done', 'an unread Done keeps its mark')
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
      sessionSummary('asking', { pendingRequests: 1, pendingQuestions: 1, lastActivityAtMs: finishedAt }),
      sessionSummary('read', { lastActivityAtMs: finishedAt - 60_000 }),
      sessionSummary('unread', { unread: true, lastActivityAtMs: finishedAt - 60_000 })
    ]
    // The current tab's Session was read just now; the one with background tasks has them still.
    const { tabs } = sessionTabs(
      sessions.map((session) => session.id),
      sessions,
      undefined,
      { backgroundTaskSessions: new Set(['tasks']), readAtMs: { read: finishedAt } }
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
      assert.equal(mark('tasks'), 'Background tasks running')
      assert.equal(mark('asking'), 'Needs answer')
      assert.equal(mark('read'), 'Done', 'the current tab keeps its Done mark for a while after it was read')
      assert.equal(mark('unread'), 'Done')

      await React.act(async () => t.mock.timers.tick(30_000))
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
