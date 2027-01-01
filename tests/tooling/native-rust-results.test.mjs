import assert from 'node:assert/strict'
import test from 'node:test'
import { analyze, summarize } from '../native-rust/measurement-results.mjs'
import { route, stream, verifyRounds } from '../native-rust/measurement-workload.mjs'
import { analyzeEveryday, everydayRoute, everydaySteps } from '../native-rust/measurement-everyday.mjs'
import { helperLaunches } from '../native-rust/measurement-counters.mjs'
import { checkRedrawBudget } from '../native-rust/journeys.mjs'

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

test('the toggle phase reports its drawn scene motion', () => {
  const run = replay(2)
  for (const mark of run.marks) mark.state.scene = { frames: mark.at / 125 }
  analyze(run)
  assert.equal(run.status, 'measured', run.reasons.join())
  assert.equal(run.metrics['scene.idle.framesPerSec'], 8)
  assert.equal(run.metrics['scene.toggle.framesPerSec'], 8)
  assert.ok(Number.isFinite(run.metrics['scene.toggle.cpuMsPerFrame']))
})

test('a scored moving phase without motion evidence withholds its cost verdict', () => {
  const run = (metrics) => ({ status: 'measured', conditions: {}, metrics })
  const pair = (number, beta, candidate) => ({ number, tauri: run(beta), gpui: run(candidate) })

  const missing = summarize([
    pair(
      1,
      { 'app.toggle.cpuPercent': 4, 'app.toggle.meanMiB': 20 },
      { 'app.toggle.cpuPercent': 3, 'app.toggle.meanMiB': 10 }
    )
  ])
  assert.equal(missing.metrics['app.toggle.cpuPercent'].verdict, 'missing motion')
  assert.equal(missing.metrics['app.toggle.meanMiB'].verdict, 'win')

  const zero = summarize([
    pair(
      1,
      { 'app.toggle.cpuPercent': 4, 'scene.toggle.framesPerSec': 0, 'app.toggle.energyJ': 2 },
      { 'app.toggle.cpuPercent': 3, 'scene.toggle.framesPerSec': 0, 'app.toggle.energyJ': 1 }
    )
  ])
  assert.equal(zero.metrics['app.toggle.cpuPercent'].verdict, 'missing motion')
  assert.equal(zero.metrics['app.toggle.energyJ'].verdict, 'missing motion')

  const partial = summarize([
    pair(
      1,
      { 'app.toggle.cpuPercent': 4, 'scene.toggle.framesPerSec': 8 },
      { 'app.toggle.cpuPercent': 3, 'scene.toggle.framesPerSec': 6 }
    ),
    pair(2, { 'app.toggle.cpuPercent': 4 }, { 'app.toggle.cpuPercent': 3 })
  ])
  assert.equal(partial.metrics['app.toggle.cpuPercent'].verdict, 'missing motion')

  const history = pair(1, { 'app.idle.cpuPercent': 2 }, { 'app.idle.cpuPercent': 3 })
  history.gpui.route = { name: 'history' }
  assert.equal(summarize([history]).metrics['app.idle.cpuPercent'].verdict, 'loss')

  const panes = pair(1, { 'app.idle.cpuPercent': 3 }, { 'app.idle.cpuPercent': 2 })
  panes.gpui.route = { name: 'panes' }
  assert.equal(summarize([panes]).metrics['app.idle.cpuPercent'].verdict, 'missing motion')

  const noNewSession = summarize([pair(1, { 'app.newSession.cpuPercent': 4 }, { 'app.newSession.cpuPercent': 3 })])
  assert.equal(noNewSession.metrics['app.newSession.cpuPercent'].verdict, 'missing motion')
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

test('the cost of reading a checkpoint is cut on either client while the uncut score stays', () => {
  for (const client of ['gpui', 'tauri']) {
    const run = replay()
    run.client = client
    if (client === 'tauri') {
      run.renderer = { webContent: 40 }
      for (const sample of run.samples) {
        const helper = sample.rows[1]
        const web = (role, pid) => ({ ...helper, role: 'com.apple.WebKit.' + role, pid, startUs: pid })
        sample.rows.push(web('WebContent', 40), web('GPU', 41), web('Networking', 42))
      }
    }
    const after30 = run.marks.find((m) => m.name === 'after30').at
    for (const sample of run.samples) if (sample.at > after30) sample.rows[0].cpuMs += 600
    const plain = replay()
    analyze(plain)
    analyze(run)
    assert.equal(run.status, 'measured', run.reasons.join())
    const processes = client === 'gpui' ? 1 : 2.5
    const added = (key) => run.metrics[key] - plain.metrics[key] * processes
    assert.ok(Math.abs(added('app.recovery.quiet.cpuPercent')) < 0.001)
    assert.ok(Math.abs(added('app.recovery.cpuPercent') - 1) < 0.001, 'the 600 ms at the mark stay in the raw score')
  }
})

test('a summary names losses, mixed pairs, unequal motion and metrics one client did not produce', () => {
  const run = (metrics) => ({ status: 'measured', conditions: {}, metrics })
  const pair = (number, beta, candidate) => ({ number, tauri: run(beta), gpui: run(candidate) })
  const result = summarize([
    pair(
      1,
      {
        ...{ a: 10, b: 10, c: 10, d: 10, lost: 1, 'scene.idle.framesPerSec': 7.5 },
        ...{ 'app.idle.cpuPercent': 4, 'app.idle.meanMiB': 470, 'provider.idle.cpuPercent': 1 }
      },
      {
        ...{ a: 8, b: 12, c: 10.4, d: 8, 'scene.idle.framesPerSec': 6 },
        ...{ 'app.idle.cpuPercent': 3, 'app.idle.meanMiB': 100, 'provider.idle.cpuPercent': 1 }
      }
    ),
    pair(2, { a: 10, b: 10, c: 10, d: 10 }, { a: 9, b: 11, c: 9.8, d: 11 })
  ])
  const verdicts = Object.fromEntries(Object.entries(result.metrics).map(([key, m]) => [key, m.verdict]))
  assert.deepEqual(verdicts, {
    a: 'win',
    b: 'loss',
    c: 'tie',
    d: 'mixed',
    'app.idle.cpuPercent': 'unequal motion',
    'app.idle.meanMiB': 'win',
    'provider.idle.cpuPercent': 'tie',
    'scene.idle.framesPerSec': undefined
  })
  assert.deepEqual(result.oneSided, [{ pair: 1, key: 'lost', beta: 1, candidate: null }])
  assert.equal(result.balanced, false)
})

test('a helper that ends before its counters are read still counts as one launch', () => {
  const host = { role: 'host', pid: 1, startUs: 1 }
  const ended = { role: 'helper', pid: 7, name: 'launchctl', parent: 1, missing: true }
  const lasting = { role: 'helper', pid: 8, name: 'worker', parent: 1, startUs: 5 }
  const samples = [
    { at: 1, rows: [host] },
    { at: 2, rows: [host, lasting], retriedAfterExit: { at: 2, rows: [host, ended] } },
    { at: 3, rows: [host, lasting] }
  ]
  assert.deepEqual(
    helperLaunches(samples).map((h) => h.name),
    ['launchctl', 'worker']
  )
})

function everyday() {
  const marks = []
  const conversation = { session_id: 'long', status: 'completed', history_at_end: true }
  const lengths = { newSession: 20000, settled: 10000, scroll: 5000, typing: 6280, away: 38000, background: 10000 }
  let at = 0
  let draft_bytes = 0
  for (const { name } of everydaySteps.filter((s) => s.op === 'mark')) {
    if (name === 'typed') draft_bytes = 40
    const state = {
      ...{ dark: true, reduce_motion: false, scale: 2, width: 1280, height: 850 },
      ...{ visible: true, active_window: true, scene: { frames: Math.min(at, 32000) / 125 } }
    }
    const shown = !['usable', 'newSession', 'opening', 'finished'].includes(name)
    marks.push({ name, at, state: { ...state, draft_bytes, ...(shown ? conversation : {}) } })
    at += lengths[name] ?? 2000
  }
  const away = marks.find((m) => m.name === 'away').at
  const record = {
    client: 'gpui',
    route: everydayRoute,
    historySeed: { sessionId: 'long', turnIds: Array.from({ length: 200 }, (_, i) => 'turn-' + i) },
    launchAt: -900,
    marks,
    away: [
      { name: 'unfocused', from: away + 3000, to: away + 13000 },
      { name: 'hidden', from: away + 20000, to: away + 30000 }
    ],
    streamEndedInSample: false,
    // Up through older Turns and back to the end.
    scrolls: [(i) => 199 - Math.floor(i / 2), (i) => 188 + Math.floor(i / 2)].map((turn) => ({
      seen: Array.from({ length: 24 }, (_, i) => 'turn-' + turn(i))
    })),
    typing: { latency_ms: Array.from({ length: 40 }, (_, i) => 10 + i) },
    samples: []
  }
  for (let t = 0; t < at; t += 500) {
    const behind = t >= away + 1000 && t < away + 15000
    const hidden = t >= away + 18000 && t < away + 31000
    const row = { pid: 10, startUs: 10, role: 'host', footprintBytes: 90 * 1024 ** 2 }
    const work = { cpuMs: t / 50, instructions: t * 1000, idleWakeups: t / 500, interruptWakeups: t / 500 }
    record.samples.push({
      ...{ at: t, unlocked: true, complete: true, power: 'AC', thermal: 0, active: !behind && !hidden, hidden },
      rows: [{ ...row, ...work, energyNj: 1e6 * (t + 1) }]
    })
  }
  return record
}

test('the everyday route scores each state in the window it needs', () => {
  const run = everyday()
  analyzeEveryday(run)
  assert.equal(run.status, 'measured', run.reasons.join())
  for (const phase of ['newSession', 'settled', 'scroll', 'typing', 'unfocused', 'hidden', 'background']) {
    assert.ok(Math.abs(run.metrics['app.' + phase + '.quiet.cpuPercent'] - 2) < 0.001, phase)
    assert.ok(Math.abs(run.metrics['app.' + phase + '.quiet.instructionsMPerSec'] - 1) < 0.001, phase)
  }
  assert.equal(run.metrics['scene.newSession.framesPerSec'], 8)
  assert.equal(run.diagnostics.typedToFrameP95Ms, 47)

  for (const corrupt of [
    (r) => (r.samples.find((s) => s.at > r.away[0].from + 1000).active = true),
    (r) => (r.samples.find((s) => s.at > r.away[1].from + 1000).hidden = false),
    (r) => (r.samples.find((s) => s.at > r.marks.find((m) => m.name === 'settled').at + 1000).active = false),
    (r) => (r.streamEndedInSample = true),
    (r) => r.scrolls.forEach((leg) => leg.seen.fill('turn-199')),
    (r) => r.scrolls[1].seen.fill('turn-188'),
    (r) => r.scrolls[0].seen.pop(),
    (r) => delete r.scrolls,
    (r) => (r.typing.latency_ms[3] = null),
    (r) => r.away.pop()
  ]) {
    const broken = everyday()
    corrupt(broken)
    analyzeEveryday(broken)
    assert.equal(broken.status, 'excluded', String(corrupt))
  }
})

test('the redraw budget rejects a returning redraw and a scene that lost its motion', () => {
  const run = (change = {}) => {
    const counts = {
      ...{ scene: [0, 0, 0, 31, 0], stream: [72, 67, 21, 0, 10] },
      ...{ caret: [10, 0, 0, 0, 10], still: [0, 0, 0, 0, 0] }
    }
    Object.assign(counts, change)
    const seconds = { scene: 4, stream: 5, caret: 5, still: 5 }
    const total = [0, 0, 0, 0, 0]
    let at = 0
    const mark = (name) => ({
      op: 'mark',
      name,
      at,
      state: {
        ...{ visible: true, active_window: true, reduce_motion: false },
        ...{ renders: total[0], transcript_renders: total[1], sidebar_list_renders: total[2] },
        scene: { moving: name === 'scene', frames: total[3] },
        composer_renders: total[4]
      }
    })
    return Object.entries(counts).flatMap(([name, added]) => {
      const from = mark(name)
      added.forEach((n, i) => (total[i] += n))
      at += seconds[name] * 1000
      return [from, mark(name + '-end')]
    })
  }
  checkRedrawBudget(run())
  // The counts of a build whose root view followed every scene frame and fragment.
  assert.throws(() => checkRedrawBudget(run({ scene: [32, 0, 0, 32] })), /root view redrawn 32 times/)
  assert.throws(() => checkRedrawBudget(run({ stream: [137, 67, 22, 0, 10] })), /root view redrawn 137 times/)
  // A build that drew every fragment twice, and one whose composer followed the reply.
  assert.throws(() => checkRedrawBudget(run({ stream: [72, 132, 22, 0, 10] })), /transcript view redrawn 132 times/)
  assert.throws(() => checkRedrawBudget(run({ stream: [72, 67, 22, 0, 67] })), /composer view redrawn 67 times/)
  assert.throws(() => checkRedrawBudget(run({ still: [6, 0, 0, 0] })), /root view redrawn 6 times/)
  assert.throws(() => checkRedrawBudget(run({ caret: [10, 10, 0, 0] })), /transcript view redrawn/)
  assert.throws(() => checkRedrawBudget(run({ stream: [72, 67, 64, 0, 10] })), /sessionList view redrawn/)
  assert.throws(() => checkRedrawBudget(run({ scene: [0, 0, 0, 24] })), /lost its motion/)
})
