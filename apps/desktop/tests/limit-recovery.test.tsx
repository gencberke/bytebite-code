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
test('a limited Turn offers Resume and Resume at reset, an armed one Resume now and Cancel, an earlier or archived one nothing', async (t) => {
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
    const { LiveLimitNotice } = await import('../src/screens/history-turn')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { createSystemClock } = await import('../src/lib/clock')
    const { limitResetLabel } = await import('../src/components/session-timeline/limit-notice-wording')
    const { limitNoticeChangesAtMs, limitNoticeView } = await import('../src/screens/limit-notice-mapping')
    const { sessionRow } = await import('../src/screens/session-list-mapping')

    t.mock.timers.enable({ apis: ['Date', 'setInterval', 'setTimeout'], now })
    const systemClock = createSystemClock()
    // A notice wakes only when its view changes, never on the every-second clock.
    let tickSubscriptions = 0
    const clock = {
      ...systemClock,
      subscribe(listener: () => void) {
        tickSubscriptions++
        return systemClock.subscribe(listener)
      }
    }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const calls: string[] = []
    const render = (row: TurnOverview, summary: SessionSummary) =>
      React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <LiveLimitNotice
              limit={{
                view: (nowMs) => limitNoticeView(row, summary, nowMs),
                changesAtMs: (nowMs) => limitNoticeChangesAtMs(row, summary, nowMs),
                onResume: () => calls.push('resume'),
                onArm: () => calls.push('arm'),
                onCancel: () => calls.push('cancel')
              }}
            />
          </PresentationClock.Provider>
        )
      )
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
      assert.ok(!buttons().includes('Resume at reset'), 'a passed reset is not offered again')

      // An archived Session resumes nothing until restored: no actions, no "Resumes at".
      await render(turn('t1', reset), {
        ...session({ turnId: 't1', resetsAtMs: reset, autoResumeAtMs: reset }),
        archive: { archivedAtMs: now }
      } as unknown as SessionSummary)
      assert.doesNotMatch(container.textContent!, /Resumes at/)
      assert.ok(!buttons().some((label) => label?.startsWith('Resume') || label === 'Cancel'))

      // The notice follows the clock: at the reset it no longer offers Resume at reset.
      const soon = Date.now() + 60_000
      await render(turn('t1', soon), session({ turnId: 't1', resetsAtMs: soon }))
      assert.ok(buttons().includes('Resume at reset'))
      await React.act(async () => t.mock.timers.tick(61_000))
      assert.match(container.textContent!, /Reset at /)
      assert.ok(!buttons().includes('Resume at reset'))

      // A reset tomorrow shows its date until midnight, then the time alone.
      const midnight = new Date(Date.now())
      midnight.setHours(24, 0, 0, 0)
      const tomorrow = midnight.getTime() + 2 * hour
      await render(turn('t1', tomorrow), session({ turnId: 't1', resetsAtMs: tomorrow }))
      assert.match(container.textContent!, new RegExp(`Resets at ${limitResetLabel(tomorrow, Date.now())}\\.`))
      await React.act(async () => t.mock.timers.tick(midnight.getTime() - Date.now() + 1000))
      assert.match(container.textContent!, new RegExp(`Resets at ${limitResetLabel(tomorrow, Date.now())}\\.`))
      assert.notEqual(limitResetLabel(tomorrow, Date.now()), limitResetLabel(tomorrow, midnight.getTime() - 1))
      assert.equal(tickSubscriptions, 0, 'no notice listens to the every-second clock')

      // An earlier limited Turn is history: no actions.
      await render(turn('t0', reset), session({ turnId: 't1', resetsAtMs: reset }))
      assert.ok(!buttons().includes('Resume'))

      // Not a limited Turn: no limit notice.
      assert.equal(limitNoticeView({ ...turn('t2'), limit: undefined }, session(), now), undefined)

      const row = sessionRow(session({ turnId: 't1', resetsAtMs: reset, autoResumeAtMs: reset }))
      assert.equal(row.state, 'limited')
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
