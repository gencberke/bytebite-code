import assert from 'node:assert/strict'
import test from 'node:test'
import { historyRoute } from '../native-rust/measurement-history.mjs'
import { analyze, summarize } from '../native-rust/measurement-results.mjs'

function replay() {
  const sessionId = 'generated'
  const turnIds = Array.from({ length: 200 }, (_, i) => 'turn-' + i)
  const state = {
    dark: true,
    reduce_motion: false,
    scale: 2,
    width: 1280,
    height: 850,
    active_window: true,
    visible: true,
    sidebar_rows: 1,
    activity: true,
    status: 'completed',
    session_id: sessionId,
    history_paging: false
  }
  const marks = []
  const mark = (name, at, turns, top, tail) =>
    marks.push({
      name,
      at,
      state: { ...state, turns, history_top_id: turnIds[top], history_at_end: tail }
    })
  mark('usable', 0)
  mark('idle', 1000, 3, 199, true)
  mark('scrollUp', 6000, 3, 199, true)
  mark('scrolledUp', 10000, 12, 190, false)
  mark('scrollDown', 11500, 12, 190, false)
  mark('scrolledDown', 15500, 12, 199, true)
  mark('after30', 45500, 12, 199, true)
  mark('after60', 75500, 12, 199, true)
  const samples = []
  for (let at = 1000; at <= 75500; at += 500) {
    const size = at >= 6000 && at < 10000 ? 30 : at >= 11500 && at < 15500 ? 50 : 900
    samples.push({
      at,
      active: true,
      unlocked: true,
      power: 'AC',
      thermal: 0,
      complete: true,
      rows: [{ role: 'host', pid: 10, startUs: 100, footprintBytes: size * 1024 ** 2, cpuMs: at / 10 }]
    })
  }
  return {
    route: historyRoute,
    historySeed: { sessionId, turnIds },
    client: 'gpui',
    launchAt: -50,
    marks,
    samples,
    sampleErrors: [],
    peer: []
  }
}

test('history route scores just the two scroll legs and anchors recovery at the return', () => {
  const run = replay()
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.equal(run.metrics['app.active.history.medianMiB'], 40)
  assert.equal(run.metrics['app.scrollUp.peakMiB'], 30)
  assert.equal(run.metrics['app.scrollDown.peakMiB'], 50)
  assert.equal(run.metrics['app.after30MiB'], 900)
  assert.deepEqual(run.observations.recoveryCheckpointsMs, [30000, 60000])
  assert.equal(run.metrics['app.stream.cpuPercent'], undefined)
})

test('prefetch alone, an unrelated Session, missing coverage and failure to return all exclude the pair', () => {
  for (const [name, patch] of [
    ['scrollDown', { history_top_id: 'turn-197' }],
    ['scrollDown', { turns: 3 }],
    ['scrolledUp', { session_id: 'other' }],
    ['scrollDown', { history_paging: true }],
    ['scrollUp', { history_top_id: undefined }],
    ['after30', { history_at_end: false }]
  ]) {
    const run = replay()
    Object.assign(run.marks.find((mark) => mark.name === name).state, patch)
    analyze(run)
    assert.equal(run.status, 'excluded')
    const other = replay()
    analyze(other)
    assert.deepEqual(summarize([{ number: 1, tauri: other, gpui: run }]).matched, [])
  }
})
