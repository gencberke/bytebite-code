import assert from 'node:assert/strict'
import test from 'node:test'
import { paneRoute, verifyPanePeer } from '../native-rust/measurement-panes.mjs'
import { analyze, summarize } from '../native-rust/measurement-results.mjs'

const prefix = 'Codex peer is working.'
function journal() {
  const events = []
  const add = (stage, value) => events.push({ pid: 15, stage, value })
  const emit = (method, params) => add('sent', { method, params })
  const turnId = 'native-turn'
  const delta = (threadId, text) => emit('item/agentMessage/delta', { threadId, turnId, delta: text })
  for (const [i, threadId] of ['a', 'b'].entries()) {
    const input = [{ type: 'text', text: paneRoute.prompts[i] }]
    add('received', { method: 'turn/start', params: { threadId, input } })
    add('turn-started', {})
    delta(threadId, prefix)
  }
  const end = (threadId, status) => {
    emit('turn/completed', { threadId, turn: { id: turnId, status } })
    add('terminal', status)
  }
  for (let n = 0; n < 60; n++) {
    delta('a', paneRoute.streams[0].reply.slice(4 * n, 4 * n + 4))
    if (n < 32) delta('b', paneRoute.streams[1].reply.slice(4 * n, 4 * n + 4))
    if (n === 31) {
      add('measure-stream-emitted', { bytes: 128 })
      add('interrupt', { threadId: 'b', turnId })
      end('b', 'interrupted')
    }
  }
  add('measure-stream-emitted', { bytes: 240 })
  end('a', 'completed')
  return events
}

function replay() {
  const turns = verifyPanePeer(journal())
  const marks = []
  const mark = (name, at, n, stopped = false) => {
    const state = {
      scale: 2,
      width: 1280,
      height: 850,
      dark: true,
      reduce_motion: false,
      visible: true,
      active_window: true,
      sidebar_rows: 12
    }
    if (n !== undefined) {
      state.pane_rows = [1, 0].map((i) => ({
        active: i === 1,
        sessionId: 'session-' + i,
        turnId: 'turn-' + i,
        prompt: turns[i].prompt,
        reply: turns[i].reply.slice(0, prefix.length + n * 4),
        status: i && stopped ? 'interrupted' : n === 60 ? 'completed' : 'working',
        lineVisible: true,
        replyVisible: true
      }))
    }
    marks.push({ name, at, state })
  }
  mark('usable', 0)
  mark('idle', 1000)
  mark('setup', 6000)
  mark('paired', 9000, 0)
  mark('together', 10000, 5)
  mark('target', 14000, 29)
  mark('interrupted', 14500, 32, true)
  mark('continued', 16500, 44, true)
  mark('settled', 21000, 60, true)
  mark('after30', 51000, 60, true)
  mark('after60', 81000, 60, true)
  const samples = []
  for (let at = 1000; at <= 81000; at += 500) {
    samples.push({
      at,
      power: 'AC',
      thermal: 0,
      active: true,
      unlocked: true,
      complete: true,
      rows: [
        { role: 'host', pid: 11, startUs: 1, cpuMs: at / 10, footprintBytes: 32 * 1024 ** 2 },
        { role: 'provider', pid: 15, startUs: 2, cpuMs: at / 20, footprintBytes: 12 * 1024 ** 2 }
      ]
    })
  }
  return { route: paneRoute, turns, marks, samples, client: 'gpui', launchAt: 0, sampleErrors: [] }
}

test('concurrent streams can share a provider and Turn ID but Stop reaches only thread B', () => {
  const run = replay()
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.equal(run.metrics['app.active.twoPanes.medianMiB'], 32)
  assert.equal(run.metrics['provider.together.peakMiB'], 12)
  const events = journal()
  events.find((e) => e.stage === 'interrupt').value.threadId = 'a'
  assert.throws(() => verifyPanePeer(events), /Stop must target B/)
})

test('a missing console observation during late recovery excludes a two-pane run', () => {
  const run = replay()
  delete run.samples.find((s) => s.at === 60000).unlocked
  analyze(run)
  assert.equal(run.status, 'excluded')
  assert.ok(run.reasons.includes('screen asleep, locked or off console'))
})

test('hidden, stale, swapped or stalled replies cannot establish two active panes', () => {
  for (const [name, i, patch] of [
    ['target', 0, { active: false }],
    ['together', 1, { replyVisible: false }],
    ['target', 0, { prompt: paneRoute.prompts[0] }],
    ['continued', 1, { reply: prefix + paneRoute.streams[0].reply.slice(0, 128) }],
    ['settled', 0, { lineVisible: false }],
    ['after60', 1, { turnId: 'other' }]
  ]) {
    const run = replay()
    Object.assign(run.marks.find((m) => m.name === name).state.pane_rows[i], patch)
    analyze(run)
    assert.equal(run.status, 'excluded')
  }
})

test('a different amount of work before Stop cannot enter paired scores', () => {
  const first = replay()
  const second = replay()
  second.turns[1].fragments++
  analyze(first)
  analyze(second)
  const summary = summarize([{ number: 1, tauri: first, gpui: second }])
  assert.deepEqual(summary.matched, [])
  assert.match(summary.excluded[0].reason, /fragment counts/)
})

test('a targeted Stop arriving before B reaches its fixed reply length cannot score', () => {
  const events = journal()
  const stop = events.splice(
    events.findIndex((e) => e.stage === 'interrupt'),
    1
  )[0]
  events.splice(
    events.findIndex((e) => e.stage === 'measure-stream-emitted'),
    0,
    stop
  )
  assert.throws(() => verifyPanePeer(events), /emission boundaries/)
})
