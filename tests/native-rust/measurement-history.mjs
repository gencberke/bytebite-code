// A fixed-input scroll into older history and back. This does not traverse
// the entire store, test anchor stability, or measure frame presentation.
import assert from 'node:assert/strict'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from '../native/codex-app.mjs'
import { SCROLL_STEP_PX } from '../native/measurement-scroll-back.mjs'

export const historyRoute = {
  name: 'history',
  store: 'stream2000',
  stepsPerLeg: 24,
  stepPx: SCROLL_STEP_PX,
  dwellMs: 160,
  settleMs: 1500
}

export async function historySeed(file) {
  const { DatabaseSync } = await import('node:sqlite')
  const db = new DatabaseSync(file, { readOnly: true })
  try {
    const turns = db.prepare('SELECT session_id, id, position, item_count FROM paging_turns ORDER BY position').all()
    assert.equal(turns.length, 200)
    const sessionId = turns[0].session_id
    assert.ok(turns.every((t, i) => t.session_id === sessionId && t.position === i && t.item_count === 10))
    return { sessionId, turnIds: turns.map((t) => t.id) }
  } finally {
    db.close()
  }
}

const { stepsPerLeg, stepPx, dwellMs, settleMs } = historyRoute
const directions = [
  ['scrollUp', 'scrolledUp', -stepPx],
  ['scrollDown', 'scrolledDown', stepPx]
]
const mark = (name) => ({ op: 'mark', name })
const pause = (ms) => ({ op: 'sleep', ms })
const wait = (state) => ({ op: 'wait', state })

export const historySteps = [
  wait({ online: true, sessions: 1, onboarding: false, session: false, editor: true, sidebar: true, activity: false }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850 }),
  { op: 'sidebar', control: 'activity' },
  wait({ activity: true }),
  { op: 'sidebar', control: 'open' },
  wait({ history: true, history_at_end: true, status: 'completed' }),
  pause(settleMs),
  mark('idle'),
  pause(5000),
  ...directions.flatMap(([start, end, delta]) => [
    mark(start),
    ...Array.from({ length: stepsPerLeg }, () => [
      // GPUI's pixel wheel delta is positive towards earlier messages.
      { op: 'scroll', x: 760, y: 360, delta: -delta },
      pause(dwellMs)
    ]).flat(),
    mark(end),
    ...(end === 'scrolledUp' ? [pause(settleMs)] : [])
  ]),
  pause(30000),
  mark('after30'),
  pause(30000),
  mark('after60'),
  pause(900)
]

export function historyMarks(marks) {
  return marks.map((m) => ({
    ...m,
    screen: m.name === 'usable' ? 'newSession' : 'history',
    round: 1,
    active: directions.some(([start]) => start === m.name)
  }))
}

export function pageHistory() {
  const panes = document.querySelectorAll('[data-slot="history-scroll"]')
  const h = window.__BYTEBITE_CODE_HISTORY_METRICS__?.()
  const pane = panes[0]
  if (
    panes.length !== 1 ||
    !h?.displayed ||
    h.frozen ||
    h.displayed.stale ||
    document.querySelector('[data-history-error]')
  )
    return { fault: true }
  const viewport = pane.getBoundingClientRect()
  const top = [...pane.querySelectorAll('[data-turn-id][data-turn-status]')].find((node) => {
    const box = node.getBoundingClientRect()
    return box.height > 0 && box.bottom > viewport.top && box.top < viewport.bottom
  })
  return {
    activity: document.querySelector('button[aria-label="Activity view"]')?.getAttribute('aria-pressed') === 'true',
    session_id: h.displayed.sessionId,
    turns: h.displayed.turns,
    history_top_id: top?.dataset.sessionId === h.displayed.sessionId ? top.dataset.turnId : null,
    history_at_end: pane.scrollHeight - pane.scrollTop - pane.clientHeight <= 2,
    history_paging: h.pendingReads !== 0,
    status: h.controlStatus
  }
}

export async function scrollHistory(browser, checkpoint) {
  const observe = async (name) => checkpoint(name, await browser.execute(pageHistory))
  const activity = browser.$('button[aria-label="Activity view"]')
  await activity.click()
  await until(async () => (await activity.getAttribute('aria-pressed')) === 'true', 'Activity view')
  await browser.$('[data-session-row-id] [role="button"]').click()
  await until(async () => (await browser.execute(pageHistory)).history_at_end, 'generated history at its end')
  await sleep(settleMs)
  await observe('idle')
  await sleep(5000)
  for (const [start, end, delta] of directions) {
    await observe(start)
    for (let i = 0; i < stepsPerLeg; i++) {
      await browser.execute((deltaY) => {
        const pane = document.querySelector('[data-slot="history-scroll"]')
        // WebKit's synthetic wheel delivers reader intent but has no native scroll default.
        pane.dispatchEvent(new WheelEvent('wheel', { deltaY, bubbles: true }))
        pane.scrollBy(0, deltaY)
      }, delta)
      await sleep(dwellMs)
    }
    await observe(end)
    if (end === 'scrolledUp') await sleep(settleMs)
  }
  await sleep(30000)
  await observe('after30')
  await sleep(30000)
  await observe('after60')
  await sleep(900)
}

// The seed has contiguous positions and opens at its latest Turn. A larger
// resident window alone is insufficient: a previously absent Turn must
// actually enter the viewport, in the same Session, before the return leg.
export function historyEvidence(record, require) {
  const { sessionId, turnIds } = record.historySeed
  const expected = historySteps.filter((s) => s.op === 'mark').map((s) => s.name)
  require(record.marks.length === expected.length &&
    record.marks.every((m, i) => m.name === expected[i]), 'missing or reordered history markers')
  const points = record.marks.slice(1).map(({ name, state }) => ({
    name,
    activity: state.activity,
    session: state.session_id,
    top: turnIds.indexOf(state.history_top_id),
    turns: state.turns,
    tail: state.history_at_end,
    paging: state.history_paging,
    status: state.status
  }))
  const point = (name) => points.find((p) => p.name === name)
  const initial = point('scrollUp')
  const earlier = point('scrollDown')
  require(points.every(
    (p) =>
      p.activity === true &&
      p.session === sessionId &&
      p.status === 'completed' &&
      Number.isInteger(p.turns) &&
      p.turns > 0 &&
      p.turns <= turnIds.length &&
      p.top >= 0
  ), 'missing or unrelated visible history')
  require(['idle', 'scrollUp', 'after30', 'after60'].every(
    (name) => point(name)?.tail === true && point(name).paging === false
  ), 'history did not open or return to its tail')
  require(initial &&
    earlier &&
    initial.turns < turnIds.length &&
    initial.top >= turnIds.length - initial.turns &&
    point('scrolledUp')?.top < turnIds.length - initial.turns &&
    earlier.turns > initial.turns &&
    earlier.top < turnIds.length - initial.turns &&
    earlier.tail === false &&
    earlier.paging === false, 'earlier Turn not proven visible after prepend')
  require(point('scrolledDown')?.top > earlier?.top, 'no visible return scroll')
  return points
}
