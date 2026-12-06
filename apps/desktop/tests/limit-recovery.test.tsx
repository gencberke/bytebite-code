import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionLimit, SessionSummary, TurnOverview } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const hour = 60 * 60 * 1000
const now = new Date(2026, 11, 6, 12, 0).getTime()
const settled = now - hour

function turn(id: string, resetsAtMs?: number): TurnOverview {
  return {
    id,
    sessionId: 's1',
    status: 'failed',
    startedAtMs: settled - 1000,
    settledAtMs: settled,
    limit: { resetsAtMs }
  } as TurnOverview
}

function session(limit?: SessionLimit): SessionSummary {
  return {
    id: 's1',
    title: 'Limited',
    provider: 'Codex',
    latestTurnStatus: 'failed',
    latestTurnPreview: 'Earlier reply',
    pendingRequests: 0,
    pendingQuestions: 0,
    unread: false,
    lastActivityAtMs: settled,
    queue: { paused: true, pauseReason: 'Usage limit reached', entries: [] },
    limit
  } as unknown as SessionSummary
}

// GEN-72: the notice offers what the engine accepts, and the sidebar says the Session waits on a limit.
test('a limited Turn offers Resume and Resume at reset, an armed one Resume now and Cancel, an earlier one nothing', async () => {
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
    const { LimitNotice } = await import('../src/components/session-timeline/limit-notice')
    const { limitResetLabel } = await import('../src/components/session-timeline/limit-notice-wording')
    const { limitNoticeView } = await import('../src/screens/limit-notice-mapping')
    const { sessionRow } = await import('../src/screens/session-list-mapping')

    const container = document.getElementById('root')!
    const root = createRoot(container)
    const calls: string[] = []
    const render = (row: TurnOverview, summary: SessionSummary) => {
      const view = limitNoticeView(row, summary, now)
      assert.ok(view)
      return React.act(async () =>
        root.render(
          <LimitNotice
            view={view}
            onResume={() => calls.push('resume')}
            onArm={() => calls.push('arm')}
            onCancel={() => calls.push('cancel')}
          />
        )
      )
    }
    const buttons = () => [...container.querySelectorAll('button')].map((button) => button.textContent)
    const click = (label: string) =>
      React.act(async () => [...container.querySelectorAll('button')].find((b) => b.textContent === label)!.click())

    try {
      const reset = now + 2 * hour
      const resetLabel = limitResetLabel(reset, now)
      assert.doesNotMatch(resetLabel, /GMT|UTC/)

      await render(turn('t1', reset), session({ turnId: 't1', resetsAtMs: reset }))
      assert.match(container.textContent!, new RegExp(`Usage limit reached.*Resets at ${resetLabel}\\.`))
      assert.ok(buttons().includes('Resume') && buttons().includes('Resume at reset') && !buttons().includes('Cancel'))
      await click('Resume')
      await click('Resume at reset')
      assert.deepEqual(calls, ['resume', 'arm'])

      await render(turn('t1', reset), session({ turnId: 't1', resetsAtMs: reset, autoResumeAtMs: reset }))
      assert.match(container.textContent!, new RegExp(`Resumes at ${resetLabel}\\.`))
      assert.ok(buttons().includes('Resume now') && buttons().includes('Cancel'))
      await click('Cancel')
      assert.equal(calls.at(-1), 'cancel')

      // A reset at or before the Turn settled cannot be armed; Resume stays.
      await render(turn('t1', settled), session({ turnId: 't1', resetsAtMs: settled }))
      assert.ok(buttons().includes('Resume'))
      assert.ok(!buttons().includes('Resume at reset'))

      // No reported reset: Resume only.
      await render(turn('t1'), session({ turnId: 't1' }))
      assert.match(container.textContent!, /Reset time unknown\./)
      assert.ok(!buttons().includes('Resume at reset'))

      // A refused automatic resume shows why and keeps Resume.
      await render(
        turn('t1', now - 1000),
        session({ turnId: 't1', resetsAtMs: now - 1000, obstacle: 'Answer the waiting request first.' })
      )
      assert.match(container.textContent!, /Could not resume automatically: Answer the waiting request first\./)
      assert.ok(buttons().includes('Resume'))

      // An earlier limited Turn is history: no actions.
      await render(turn('t0', reset), session({ turnId: 't1', resetsAtMs: reset }))
      assert.ok(!buttons().includes('Resume'))

      // Not a limited Turn: no limit notice.
      assert.equal(limitNoticeView({ ...turn('t2'), limit: undefined }, session(), now), undefined)

      const row = sessionRow(session({ turnId: 't1', resetsAtMs: reset, autoResumeAtMs: reset }))
      assert.equal(row.state, 'limited')
      assert.match(row.preview!, /^Usage limit reached\. Resumes at /)
      assert.equal(sessionRow(session()).state, 'failed')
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
