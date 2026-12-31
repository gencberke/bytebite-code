import assert from 'node:assert/strict'
import test from 'node:test'
import { analyze, summarize } from '../native-rust/measurement-results.mjs'
import { route, stream, verifyRounds } from '../native-rust/measurement-workload.mjs'

test('a checkpoint after the first app cannot exclude the completed pair later', () => {
  const pair = { number: 1, tauri: { status: 'measured', conditions: { ac: true }, metrics: { cpu: 6 } } }
  const first = summarize([pair])
  assert.deepEqual(first.matched, [])
  assert.deepEqual(
    first.excluded.map((row) => row.pair),
    [1]
  )

  pair.gpui = { status: 'measured', conditions: { ac: false }, metrics: { cpu: 4 } }
  assert.deepEqual(summarize([pair]).matched, [])
  pair.gpui.conditions.ac = true
  const done = summarize([pair])
  assert.deepEqual(done.matched, [1])
  assert.deepEqual(done.excluded, [])
  assert.equal(done.metrics.cpu.difference.median, -2)
})

// Replay the original unannotated journal at 500 ms cadence. Between active
// intervals the host is much larger, so any leaked wait changes the peak.
function replay(rounds = 1, period = 12000) {
  const state = {
    dark: true,
    reduce_motion: false,
    scale: 2,
    width: 1280,
    height: 850,
    sidebar_rows: 6,
    visible: true,
    active_window: true
  }
  const marks = []
  const mark = (name, at, extra = {}) => marks.push({ name, at, state: { ...state, draft_bytes: 0, ...extra } })
  mark('usable', 0)
  mark('idle', 0)
  for (let i = 0; i < rounds; i++) {
    const base = i * period
    mark('toggle', base + 3000)
    mark('toggled', base + 6000)
    mark('send', base + 6500)
    const working = { session_id: 'session-' + i, turn_id: 'turn-' + i, status: 'working' }
    mark('stream', base + 7000, working)
    mark('stop', base + 10000, { ...working, draft_bytes: 1 })
    mark('interrupted', base + 10500, { ...working, status: 'interrupted', draft_bytes: 1 })
  }
  const end = marks.at(-1).at
  mark('after30', end + 30000)
  mark('after60', end + 60000)
  const samples = []
  for (let at = 0; at <= end + 60000; at += 500) {
    const t = at % period
    const round = Math.floor(at / period)
    const active = at < end && ((t >= 3000 && t < 6000) || (t >= 7000 && t < 10000))
    const size = active ? (t < 6000 ? 10 : 30) + 100 * round : 900
    const tick = at / 500 + round * 1000
    const row = (role, pid, memory) => ({
      role,
      pid,
      startUs: pid * 1000,
      footprintBytes: memory * 1024 ** 2,
      cpuMs: tick * 50,
      idleWakeups: tick,
      interruptWakeups: tick * 3,
      energyNj: 1e9 * (tick + 1)
    })
    samples.push({
      at,
      active: true,
      unlocked: true,
      complete: true,
      power: 'AC',
      thermal: 0,
      rows: [row('host', 10, size), row('helper', 20, 1), row('provider', 30, 7)]
    })
  }
  return {
    client: 'gpui',
    launchAt: -100,
    marks,
    samples,
    sampleErrors: [],
    peer: Array.from({ length: rounds }, () => ({ stage: 'turn-started', pid: 30 }))
  }
}

test('active samples stay on their screen and round, with no setup or recovery in the active peak', () => {
  const run = replay(2)
  analyze(run)
  assert.equal(run.status, 'measured')
  const m = run.metrics
  assert.equal(m['app.active.medianMiB'], 71)
  assert.equal(m['app.active.peakMiB'], 131)
  assert.equal(m['app.active.newSession.medianMiB'], 61)
  assert.equal(m['app.active.conversation.peakMiB'], 131)
  assert.equal(m['app.round1.active.conversation.medianMiB'], 31)
  assert.equal(m['app.round2.active.newSession.peakMiB'], 111)
  assert.equal(m['app.peakMiB'], 901)
  assert.equal(m['app.after30MiB'], 901)
  assert.equal(m['total.active.medianMiB'], 78)
  assert.equal(m['app.stream.cpuPercent'], 20)
  assert.equal(m['app.stream.idleWakeupsPerSec'], 4)
  assert.equal(m['provider.stream.interruptWakeupsPerSec'], 6)
  assert.equal(m['app.stream.energyJ'], 20)
  assert.equal(m['web.stream.cpuPercent'], undefined)
  const single = replay()
  analyze(single)
  assert.deepEqual(summarize([{ number: 1, tauri: single, gpui: run }]).matched, [])
})

test('late recovery isolates seconds 30 to 60 from animated idle and early cleanup', () => {
  const run = replay()
  const start = run.marks.find((m) => m.name === 'interrupted').at
  for (const sample of run.samples) {
    const elapsed = sample.at - start
    if (elapsed < 0) continue
    const [host, helper, provider] = sample.rows
    host.cpuMs = 5000 + Math.min(elapsed, 30000) + Math.max(0, elapsed - 30000) / 100
    helper.cpuMs = 5000
    provider.cpuMs = 5000 + elapsed / 10
    if (elapsed < 30000) host.footprintBytes = 1000 * 1024 ** 2
  }
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.equal(run.metrics['app.lateRecovery.cpuPercent'], 1)
  assert.equal(run.metrics['app.lateRecovery.peakMiB'], 901)
  assert.equal(run.metrics['app.recovery.cpuPercent'], 50.5)
  assert.equal(run.metrics['app.idle.cpuPercent'], 20)
  assert.equal(run.metrics['provider.lateRecovery.cpuPercent'], 10)
  assert.equal(run.metrics['total.lateRecovery.cpuPercent'], 11)
})

test('a missing energy reading or a helper counter reset omits just the affected scores', () => {
  const run = replay()
  const [host, helper] = run.samples.find((s) => s.at === 8000).rows
  delete host.energyNj
  helper.idleWakeups -= 2
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.ok(run.missing.includes('app.stream.energyJ'))
  assert.ok(run.missing.includes('total.stream.idleWakeupsPerSec'))
  assert.equal(run.metrics['app.stream.idleWakeupsPerSec'], undefined)
  assert.equal(run.metrics['app.stream.interruptWakeupsPerSec'], 12)
  assert.equal(run.metrics['provider.stream.energyJ'], 5)
  assert.equal(run.metrics['app.toggle.idleWakeupsPerSec'], 4)
})

test('reused helper PID invalidates rates even if process identities match again at the endpoints', () => {
  const run = replay()
  run.samples.find((s) => s.at === 8000).rows[1].startUs++
  analyze(run)
  assert.ok(run.missing.includes('app.stream.cpuPercent'))
  assert.ok(run.missing.includes('total.stream.interruptWakeupsPerSec'))
  assert.equal(run.metrics['provider.stream.cpuPercent'], 10)
  assert.equal(run.metrics['app.active.peakMiB'], 31)
})

test('a warm-up stream validates its own provider without contributing active samples', () => {
  const run = replay(2)
  for (const mark of run.marks) mark.round = mark.at < 12000 ? 0 : 1
  run.peer[0].pid = 40
  for (const sample of run.samples) {
    if (sample.at < 12000) sample.rows[2].pid = 40
  }
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.equal(run.metrics['app.active.medianMiB'], 121)
  assert.equal(run.metrics['app.stream.energyJ'], 10)
  assert.equal(run.metrics['app.round1.active.newSession.medianMiB'], 111)
})

test('the shared route excludes warm-up and compares the same recovery point across measured rounds', () => {
  const run = replay(3, 15000)
  run.route = route
  for (const sample of run.samples) {
    if (sample.at === 30500) sample.rows[0].footprintBytes = 73 * 1024 ** 2
  }
  analyze(run)
  assert.equal(run.status, 'measured')
  assert.equal(run.metrics['app.active.medianMiB'], 171)
  assert.equal(run.metrics['app.round1.after5MiB'], 74)
  assert.equal(run.metrics['app.round2.after5MiB'], 901)
  assert.deepEqual(
    run.observations.rounds.map((r) => r.round),
    [0, 1, 2]
  )
  const reduced = replay(3, 15000)
  reduced.route = route
  for (const mark of reduced.marks) mark.state.reduce_motion = true
  analyze(reduced)
  assert.equal(reduced.status, 'excluded')
  assert.ok(reduced.reasons.includes('Full Motion required'))

  const asleep = replay(3, 15000)
  asleep.route = route
  asleep.samples[Math.floor(asleep.samples.length / 2)].unlocked = false
  analyze(asleep)
  assert.equal(asleep.status, 'excluded')
  assert.ok(asleep.reasons.includes('screen asleep, locked or off console'))
})

test('one shared peer can reuse a Turn ID in distinct threads, but Stop must match both IDs', () => {
  const journal = route.prompts.flatMap((text, round) => {
    const threadId = 'thread-' + round
    const turnId = 'native-turn'
    const event = (stage, value) => ({ pid: 123, stage, value })
    return [
      event('received', { method: 'turn/start', params: { threadId, input: [{ type: 'text', text }] } }),
      event('turn-started', {}),
      ...Array.from({ length: 1 + stream.fragments }, () =>
        event('sent', { method: 'item/agentMessage/delta', params: { threadId, turnId } })
      ),
      event('measure-stream-emitted', { bytes: stream.totalBytes }),
      event('interrupt', { threadId, turnId }),
      event('sent', { method: 'turn/completed', params: { threadId, turn: { id: turnId, status: 'interrupted' } } }),
      event('terminal', 'interrupted')
    ]
  })
  assert.equal(verifyRounds(journal).length, 3)
  assert.throws(() => verifyRounds([...journal, journal[0]]), /one send per round/)
  journal.findLast((e) => e.stage === 'interrupt').value.threadId = 'thread-0'
  assert.throws(() => verifyRounds(journal), /Stop targeted/)
})

function withRenderRows() {
  const run = replay(3, 15000)
  run.route = route
  run.renderRows = route.prompts.flatMap((_, round) =>
    ['send', 'key', 'stop'].map((kind, index) => {
      const inputMs = round * 15000 + 6500 + [0, 500, 3500][index]
      return { round, kind, sessionId: 'session-' + round, turnId: 'turn-' + round, inputMs, renderMs: inputMs + 28 }
    })
  )
  return run
}

test('callback timing uses the app clock and never enters the paired resource scores', () => {
  const run = withRenderRows()
  analyze(run)
  assert.equal(run.renderProbe.status, 'observed')
  assert.equal(run.renderProbe.observations.length, 9)
  assert.equal(run.renderProbe.observations.at(-1).elapsedMs, 28)
  assert.equal(run.observations.stopToInterruptedObservedMs, 500)
  assert.ok(!Object.keys(run.metrics).some((key) => key.includes('render')))
})

test('missing events, stale identities and bad clocks cannot fall back to driver polling', () => {
  for (const corrupt of [
    (run) => run.renderRows.pop(),
    (run) => run.renderRows.push(run.renderRows[0]),
    (run) => {
      run.renderRows.at(-1).sessionId = 'session-1'
    },
    (run) => {
      run.renderRows[2].turnId = 'unrelated'
    },
    (run) => {
      run.renderRows[4].renderMs = null
    },
    (run) => {
      run.renderRows[3].inputMs = 0
    },
    (run) => {
      // WebKit exposed the text in DOM before its following callback.
      run.renderRows[4].inputMs = run.renderRows[3].renderMs - 1
    },
    (run) => {
      run.renderRows[0].error = 'focus lost'
    },
    (run) => {
      run.marks.find((m) => m.name === 'interrupted').state.visible = false
    }
  ]) {
    const run = withRenderRows()
    corrupt(run)
    analyze(run)
    assert.equal(run.renderProbe.status, 'excluded')
    assert.ok(run.renderProbe.reasons.length > 0)
    assert.deepEqual(run.renderProbe.observations, [])
  }
})

test('an unsent stream edit must remain on its own Session through Stop', () => {
  for (const [name, bytes] of [
    ['interrupted', 0],
    ['toggle', 1]
  ]) {
    const run = withRenderRows()
    run.marks.findLast((m) => m.name === name).state.draft_bytes = bytes
    analyze(run)
    assert.equal(run.status, 'excluded')
  }
})
