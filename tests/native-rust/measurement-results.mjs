// Report matched resource phases only. Different event drivers make absolute
// launch and acknowledgement observations useful diagnostics, not A/B scores.
import { checkPaneEvidence, paneMarks } from './measurement-panes.mjs'
import { checkPreviewEvidence, previewMarks } from './measurement-preview.mjs'
import { historyEvidence, historyMarks } from './measurement-history.mjs'
import { cadenceEvidence, launchEvidence } from './measurement-cadence.mjs'
import { renderObservations } from './measurement-paint.mjs'
import { helperLaunches } from './measurement-counters.mjs'

const mib = 1024 ** 2
const web = (row) => row.role.startsWith('com.apple.WebKit.')
const provider = (row) => row.role === 'provider'
export const groups = { app: (row) => !provider(row), provider, web, total: () => true }
const sum = (rows, field) => rows.reduce((n, row) => n + row[field], 0)
const mean = (values) => values.reduce((a, b) => a + b, 0) / values.length
const identity = (r) => [r.pid, r.startUs, r.role].join('/')
export const footprint = (sample, accept) => sum(sample.rows.filter(accept), 'footprintBytes') / mib

// A mark describes the interval starting at it, until (but excluding) the
// next mark. Keep setup, input preparation, observation and recovery out.
export function markScreens(marks, warmupRounds = 0) {
  let iteration = 0
  return marks.map((mark) => {
    if (mark.name === 'toggle') iteration++
    const conversation = ['stream', 'stop', 'interrupted', 'after30', 'after60'].includes(mark.name)
    return {
      round: Math.max(0, iteration - warmupRounds),
      screen: conversation ? 'conversation' : 'newSession',
      active: mark.name === 'toggle' || mark.name === 'stream',
      ...mark
    }
  })
}

// Compare each process independently. A growing counter in one helper must
// never hide a reset, missing sample or PID reuse in another.
function counterDelta(samples, accept, field) {
  let previous
  let delta = 0
  for (const sample of samples) {
    const current = new Map()
    for (const row of sample.rows.filter(accept)) {
      const id = identity(row)
      const value = row[field]
      if (!Number.isFinite(value) || value < 0 || current.has(id)) return null
      if (field !== 'cpuMs' && !Number.isSafeInteger(value)) return null
      if (field === 'energyNj' && value === 0) return null
      if (previous) {
        if (!previous.has(id) || value < previous.get(id)) return null
        delta += value - previous.get(id)
      }
      current.set(id, value)
    }
    if (!current.size || (previous && previous.size !== current.size)) return null
    previous = current
  }
  return delta
}

const elapsed = (intervals) => intervals.reduce((ms, rows) => ms + (rows.at(-1).at - rows[0].at), 0)

export function phaseCounters(metrics, missing, prefix, intervals, accept) {
  // Never subtract across a pause between rounds.
  const elapsedMs = elapsed(intervals)
  // Counters added later are absent from earlier raw records, not failed.
  const recorded = (field) => intervals.some((rows) => rows.some((s) => s.rows.some((r) => field in r)))
  for (const [field, metric, multiplier, optional] of [
    ['cpuMs', 'cpuPercent', 100 / elapsedMs],
    ['idleWakeups', 'idleWakeupsPerSec', 1000 / elapsedMs],
    ['interruptWakeups', 'interruptWakeupsPerSec', 1000 / elapsedMs],
    // Cut phases differ in length between clients, so only their power compares.
    ...(prefix.endsWith('.quiet') ? [] : [['energyNj', 'energyJ', 1e-9]]),
    ['energyNj', 'powerMw', 1e-3 / elapsedMs],
    ['instructions', 'instructionsMPerSec', 1e-3 / elapsedMs, true],
    ['cycles', 'cyclesMPerSec', 1e-3 / elapsedMs, true],
    ['gpuNs', 'gpuMsPerSec', 1e-3 / elapsedMs, true],
    ['diskReadBytes', 'diskReadKiBPerSec', 1000 / 1024 / elapsedMs, true],
    ['diskWriteBytes', 'diskWriteKiBPerSec', 1000 / 1024 / elapsedMs, true],
    ['logicalWriteBytes', 'logicalWriteKiBPerSec', 1000 / 1024 / elapsedMs, true]
  ]) {
    if (optional && !recorded(field)) continue
    const values = intervals.map((rows) => counterDelta(rows, accept, field))
    const key = prefix + '.' + metric
    if (elapsedMs > 0 && values.every(Number.isFinite)) metrics[key] = values.reduce((a, b) => a + b, 0) * multiplier
    else missing.push(key)
  }
}

// Reading the state at a mark runs inside the measured app: a snapshot and a
// journal line on GPUI, a script evaluation on the beta. Cut the same time
// around every mark on both clients. The uncut figures stay beside these.
const observer = { beforeMs: 100, afterMs: 700 }

export function withoutObserver(intervals, marks) {
  const kept = []
  for (const rows of intervals) {
    let run = [rows[0]]
    for (let i = 1; i < rows.length; i++) {
      const from = rows[i - 1].at
      const to = rows[i].at
      if (marks.some(({ at }) => to > at - observer.beforeMs && from < at + observer.afterMs)) {
        if (run.length > 1) kept.push(run)
        run = []
      }
      run.push(rows[i])
    }
    if (run.length > 1) kept.push(run)
  }
  return kept
}

// Machine readings, never part of an app total. The system compositor also
// serves every other window, so use them on a quiet desktop only.
export function deviceCounters(metrics, prefix, intervals) {
  const span = elapsed(intervals)
  const delta = (read) => {
    const parts = intervals.map((rows) => read(rows.at(-1)) - read(rows[0]))
    return parts.every((n) => Number.isFinite(n) && n >= 0) ? parts.reduce((a, b) => a + b, 0) : null
  }
  const put = (name, value, multiplier) => {
    if (value !== null && span > 0) metrics['device.' + prefix + '.' + name] = value * multiplier
  }
  put(
    'windowServerCpuPercent',
    delta((s) => s.device?.windowServerCpuMs),
    100 / span
  )
  put(
    'windowServerGpuMsPerSec',
    delta((s) => s.device?.windowServerGpuNs),
    1e-3 / span
  )
  put(
    'busyCpuPercent',
    delta((s) => s.device?.busyMs),
    100 / span
  )
}

const sceneFrames = (mark) => mark?.state.scene?.frames ?? mark?.state.scene_frames

/** Drawn scene frames, so both clients are compared at the motion they showed. */
export function sceneMetrics(metrics, phase, from, to, cpuPercent) {
  const frames = sceneFrames(to) - sceneFrames(from)
  if (!(frames > 0)) return
  const perSecond = (frames * 1000) / (to.at - from.at)
  metrics['scene.' + phase + '.framesPerSec'] = perSecond
  if (Number.isFinite(cpuPercent)) metrics['scene.' + phase + '.cpuMsPerFrame'] = (cpuPercent * 10) / perSecond
}

// Scored phases that show an animated scene. Their cost comparison needs
// drawn motion from both clients; a static or missing scene cannot pass.
const movingPhases = new Set(['idle', 'toggle', 'newSession'])

function scenePhaseMetrics(metrics, phase, intervals, cpuPercent) {
  const spans = intervals.map(({ from, to }) => ({
    frames: sceneFrames(to) - sceneFrames(from),
    ms: to.at - from.at
  }))
  if (!spans.length || spans.some(({ frames, ms }) => !(frames > 0) || !(ms > 0))) return
  const frames = spans.reduce((total, span) => total + span.frames, 0)
  const ms = spans.reduce((total, span) => total + span.ms, 0)
  const perSecond = (frames * 1000) / ms
  metrics['scene.' + phase + '.framesPerSec'] = perSecond
  if (Number.isFinite(cpuPercent)) metrics['scene.' + phase + '.cpuMsPerFrame'] = (cpuPercent * 10) / perSecond
}

// Deterministic work of the GPUI views between two marks. A redraw that comes
// back shows here even when CPU time hides it. Diagnostic, never a score.
export function viewWork(marks, turns) {
  const counters = { root: 'renders', transcript: 'transcript_renders', composer: 'composer_renders' }
  counters.sessionList = 'sidebar_list_renders'
  let streamed = 0
  return marks.slice(0, -1).flatMap((mark, i) => {
    const next = marks[i + 1]
    const seconds = (next.at - mark.at) / 1000
    if (!Number.isFinite(mark.state.renders) || !(seconds > 0)) return []
    const row = { name: mark.name, round: mark.round, seconds }
    for (const [name, field] of Object.entries(counters)) {
      const count = next.state[field] - mark.state[field]
      if (Number.isFinite(count)) row[name] = count
    }
    const [a, b] = [mark.state.scene, next.state.scene]
    if (a && b) {
      row.sceneFrames = b.frames - a.frames
      row.sceneLayoutMs = (b.layout_ns - a.layout_ns) / 1e6
      row.scenePaintMs = (b.paint_ns - a.paint_ns) / 1e6
    }
    if (mark.name === 'stream') row.rootPerFragment = row.root / turns?.[streamed++]?.fragments
    return [row]
  })
}

export function analyze(record) {
  // Replaying earlier raw records uses the same screen boundaries.
  const history = record.route?.name === 'history'
  const panes = record.route?.name === 'panes'
  const preview = record.route?.name === 'preview'
  if (preview) record.marks = previewMarks(record.marks)
  else if (history) record.marks = historyMarks(record.marks)
  else if (panes) record.marks = paneMarks(record.marks)
  else if (record.marks.some((m) => m.active === undefined))
    record.marks = markScreens(record.marks, record.route?.warmupRounds)
  const first = (name) => record.marks.find((m) => m.name === name)
  const usable = first('usable')
  const idle = first('idle')
  const recovery = record.marks.findLast(
    (m) => m.name === (preview ? 'hidden' : history ? 'scrolledDown' : panes ? 'settled' : 'interrupted')
  )
  const after30 = first('after30')
  const after60 = first('after60')
  const reasons = new Set()
  if (record.diagnostic) reasons.add('background diagnostic, no paired score')
  const require = (ok, reason) => {
    if (!ok) reasons.add(reason)
  }
  const points = record.marks.filter((m) => m.at >= idle.at)
  const samples = record.samples.filter((s) => s.at >= idle.at && s.at <= after60.at)
  const all = record.samples.filter((s) => s.at >= usable.at && s.at <= after60.at + 800)
  const { dark, reduce_motion, scale } = idle.state
  const activeIntervals = []
  const route = []
  for (const [i, mark] of record.marks.entries()) {
    const next = record.marks[i + 1]
    if (next) require(next.at >= mark.at, 'out-of-order markers')
    if (!mark.active || !next) continue
    const { name, round, screen, at } = mark
    route.push({ name, round, screen })
    const rows = samples.filter((s) => s.at >= at && s.at < next.at)
    require(rows.length >= 5 && rows[0].at <= at + 1000 && rows.at(-1).at >= next.at - 1000, 'insufficient ' +
      name +
      ' coverage')
    activeIntervals.push({ name, round, screen, rows, from: mark, to: next })
  }
  record.conditions = {
    dark,
    reduce_motion,
    scale,
    power: samples[0]?.power,
    lowPower: samples[0]?.device?.lowPower,
    route,
    workload: record.route
  }
  let previewPhases
  if (preview) {
    previewPhases = checkPreviewEvidence(record, require)
    require(reduce_motion === false, 'Full Motion required')
  } else if (history) {
    record.historyEvidence = historyEvidence(record, require)
    record.conditions.sessionId = record.historySeed.sessionId
    require(reduce_motion === false, 'Full Motion required')
  } else if (panes) {
    checkPaneEvidence(record, require)
    record.conditions.targetFragments = record.turns[1].fragments
    require(reduce_motion === false, 'Full Motion required')
  } else if (record.route) {
    const names = ['toggle', 'toggled', 'send', 'stream', 'stop', 'interrupted']
    const expected = ['usable', 'idle', ...record.route.prompts.flatMap(() => names), 'after30', 'after60']
    require(record.marks.length === expected.length &&
      record.marks.every((m, i) => m.name === expected[i]), 'incomplete round markers')
    require(reduce_motion === false, 'Full Motion required')
    if (record.route.streamKey) {
      const fresh = record.marks.filter((m) => m.name === 'toggle' || m.name === 'stream')
      const typed = record.marks.filter((m) => m.name === 'stop' || m.name === 'interrupted')
      require(fresh.every((m) => m.state.draft_bytes === 0), 'unexpected existing draft')
      require(typed.every((m) => m.state.draft_bytes === 1), 'stream edit missing before or after Stop')
      record.renderProbe = renderObservations(record)
    }
  }
  // Round zero is reserved for warm-up. It still requires full coverage
  // and its own provider, but contributes no active or phase scores.
  const active = activeIntervals.filter((a) => a.round > 0)
  const rounds = [...new Set(active.map((a) => a.round))]
  require(rounds.length > 0 &&
    rounds.every((round) => {
      const names = active.filter((a) => a.round === round).map((a) => a.name)
      if (preview) return names.includes('expanded')
      if (panes) return names.includes('together')
      if (history) return names.includes('scrollUp') && names.includes('scrollDown')
      return names.includes('toggle') && names.includes('stream')
    }), 'incomplete active round')
  if (record.route && !history && !panes && !preview) {
    require(rounds.length === record.route.prompts.length - record.route.warmupRounds, 'missing measured round')
  }
  require(Number.isFinite(scale) &&
    typeof dark === 'boolean' &&
    typeof reduce_motion === 'boolean', 'unknown appearance')
  require(usable.state.sidebar_rows > 0, 'empty sidebar at launch')
  require(points.every(
    ({ state: s }) =>
      s.width === 1280 && s.height === 850 && s.scale === scale && s.dark === dark && s.reduce_motion === reduce_motion
  ), 'viewport or settings changed')
  require(record.marks.every(({ state: s }) => s.active_window && s.visible), 'window inactive or occluded')
  require(record.marks.every(({ state: s }) => !s.fault), 'application notice or fault')
  require(samples.length > 0 && samples.every((s) => s.active), 'foreground lost')
  require(samples.every((s) => s.unlocked === true), 'screen asleep, locked or off console')
  require(samples.every(
    (s) => s.power !== 'unknown' && s.power === samples[0].power && s.thermal < 2
  ), 'power or thermal state')
  require(samples.every((s, i) => !i || (s.at > samples[i - 1].at && s.at - samples[i - 1].at <= 1000)), 'sampling gap')
  require(!record.sampleErrors.some((e) => e.at >= usable.at && e.at <= after60.at), 'sampler failed')
  require(all.every(
    (s) =>
      s.complete &&
      s.rows.filter((r) => r.role === 'host').length === 1 &&
      s.rows.every(
        (r) => !r.missing && !r.incomplete && r.pid > 0 && r.startUs > 0 && Number.isFinite(r.footprintBytes)
      )
  ), 'incomplete process attribution')
  require(new Set(all.map((s) => identity(s.rows.find((r) => r.role === 'host') ?? {}))).size ===
    1, 'host identity changed')
  if (record.client === 'tauri') {
    require(samples.every(
      (s) =>
        s.rows.some((r) => web(r) && r.pid === record.renderer.webContent) &&
        ['com.apple.WebKit.Networking', 'com.apple.WebKit.GPU'].every((role) => s.rows.some((r) => r.role === role))
    ), 'renderer, GPU or network helper missing')
  } else if (!preview) {
    require(!record.samples.some((s) => s.rows.some(web)), 'unexpected WebKit process in candidate coalition')
  }
  const peers = panes || preview ? [] : record.peer.filter((e) => e.stage === 'turn-started')
  const streams = activeIntervals.filter((a) => a.name === 'stream')
  require(peers.length === streams.length &&
    streams.every(({ rows }, i) =>
      rows.every((s) => s.rows.some((r) => provider(r) && r.pid === peers[i]?.pid))
    ), 'scripted provider attribution missing')
  // Driver observations include polling and setup costs. Keep the warm-up
  // visible in the journal, separate from the first measured observations.
  const observed = streams.map(({ round }, i) => {
    const at = (name) => record.marks.filter((m) => m.name === name)[i]?.at
    return {
      round,
      toggleSeriesMs: at('toggled') - at('toggle'),
      sendToPartialObservedMs: at('stream') - at('send'),
      stopToInterruptedObservedMs: at('interrupted') - at('stop')
    }
  })
  record.observations = {
    launchToUsableUpperBoundMs: usable.at - record.launchAt,
    ...observed.find((row) => row.round > 0),
    rounds: observed,
    recoveryCheckpointsMs: [after30.at - recovery.at, after60.at - recovery.at]
  }
  const metrics = {}
  const missing = []
  const start = first(history ? 'scrollUp' : panes || preview ? 'setup' : 'toggle')
  const lateStart = recovery.at + 30000
  const lateEnd = recovery.at + 60000
  const phases = {
    ...previewPhases,
    idle: [samples.filter((s) => s.at < start.at)],
    recovery: [samples.filter((s) => s.at >= recovery.at)],
    lateRecovery: [samples.filter((s) => s.at >= lateStart && s.at <= lateEnd)]
  }
  require(samples[0]?.at <= idle.at + 1000 && samples.at(-1)?.at >= after60.at - 1000, 'insufficient sample coverage')
  for (const { name, rows } of active) (phases[name] ??= []).push(rows)
  // The first partial reply and the driver's own input end within 1.5 s. The
  // peer sends for longer than 4.5 s, so this part never contains a tail.
  if (record.stream && phases.stream) {
    const steady = active
      .filter((a) => a.name === 'stream')
      .map(({ round, rows }) => {
        const { at } = record.marks.find((m) => m.name === 'stream' && m.round === round)
        return rows.filter((s) => s.at >= at + 1500 && s.at <= at + 4500)
      })
    if (steady.every((rows) => rows.length >= 5)) phases.steadyStream = steady
  }
  // A fixed point on the interrupted conversation, before navigation.
  // This is a short recovery observation, not proof of a settled plateau.
  const checkpoints = [
    ['after30MiB', lateStart],
    ['after60MiB', lateEnd]
  ]
  if (record.route && !history && !panes && !preview) {
    for (const mark of record.marks.filter((m) => m.name === 'interrupted' && m.round > 0)) {
      const next = record.marks.find((m) => m.name === 'toggle' && m.at > mark.at)
      require(!next || next.at >= mark.at + record.route.settleMs, 'short recovery before next round')
      checkpoints.push(['round' + mark.round + '.after5MiB', mark.at + 5000])
    }
  }
  for (const [name, accept] of Object.entries(groups)) {
    for (const [phase, intervals] of Object.entries(phases)) {
      if (intervals.some((rows) => rows.length < 5)) {
        reasons.add('insufficient ' + phase + ' coverage')
        continue
      }
      const values = intervals.flat().map((s) => footprint(s, accept))
      const prefix = name + '.' + phase
      metrics[prefix + '.peakMiB'] = Math.max(...values)
      metrics[prefix + '.meanMiB'] = mean(values)
      phaseCounters(metrics, missing, prefix, intervals, accept)
      const quiet = withoutObserver(intervals, record.marks)
      if (quiet.length) phaseCounters(metrics, missing, prefix + '.quiet', quiet, accept)
      if (name === 'app') deviceCounters(metrics, phase, intervals)
    }
    const summarizeActive = (prefix, intervals) => {
      const rows = intervals.flatMap((a) => a.rows)
      if (!rows.length) return
      const values = rows.map((s) => footprint(s, accept))
      metrics[prefix + '.medianMiB'] = distribution(values).median
      metrics[prefix + '.peakMiB'] = Math.max(...values)
    }
    const summarizeScreens = (prefix, intervals) => {
      summarizeActive(prefix, intervals)
      for (const screen of new Set(intervals.map((a) => a.screen))) {
        summarizeActive(
          prefix + '.' + screen,
          intervals.filter((a) => a.screen === screen)
        )
      }
    }
    summarizeScreens(name + '.active', active)
    for (const round of rounds) {
      summarizeScreens(
        name + '.round' + round + '.active',
        active.filter((a) => a.round === round)
      )
    }
    if (samples.length) metrics[name + '.peakMiB'] = Math.max(...samples.map((s) => footprint(s, accept)))
    for (const [key, target] of checkpoints) {
      const nearest = all.reduce(
        (best, s) => (!best || Math.abs(s.at - target) < Math.abs(best.at - target) ? s : best),
        null
      )
      if (!nearest || Math.abs(nearest.at - target) > 750) reasons.add('missing recovery checkpoint')
      else metrics[name + '.' + key] = footprint(nearest, accept)
    }
  }
  if (!history) sceneMetrics(metrics, 'idle', idle, start, metrics['app.idle.cpuPercent'])
  if (!history && !panes) {
    // Any active phase on a moving screen reports its drawn motion too.
    const onScene = new Set(active.filter(({ screen }) => screen === 'newSession').map(({ name }) => name))
    for (const phase of onScene) {
      scenePhaseMetrics(
        metrics,
        phase,
        active.filter(({ name }) => name === phase),
        metrics['app.' + phase + '.cpuPercent']
      )
    }
  }
  if (record.client === 'gpui') record.work = viewWork(record.marks, record.turns)
  record.helpers = helperLaunches(record.samples)
  record.diagnostics = observedLatency(record)
  if (record.frameDiagnostic) {
    record.cadence = cadenceEvidence(record)
    record.launchEvidence = launchEvidence(record)
    reasons.add('callback diagnostic, no resource score')
  }
  record.metrics = record.frameDiagnostic ? {} : metrics
  record.missing = missing
  record.reasons = [...reasons]
  record.status = reasons.size ? 'excluded' : 'measured'
}

// Named beside the paired scores so that a loss stays visible. The drivers
// differ, so launch is an upper bound and neither clock sees the display.
function observedLatency(record) {
  const rows = { launchToUsableUpperBoundMs: record.observations.launchToUsableUpperBoundMs }
  const measured = record.renderProbe?.observations.filter((row) => row.round >= record.route.warmupRounds) ?? []
  for (const kind of ['send', 'key', 'stop']) {
    const times = measured.filter((row) => row.kind === kind).map((row) => row.elapsedMs)
    if (times.length) rows[kind + 'ToFrameMs'] = distribution(times).median
  }
  return rows
}

export function distribution(values) {
  const sorted = [...values].sort((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return {
    n: values.length,
    min: sorted[0],
    max: sorted.at(-1),
    median: (sorted[middle] + sorted[sorted.length - 1 - middle]) / 2
  }
}

export function summarize(pairs) {
  const rows = {}
  const diagnosticRows = {}
  const oneSided = []
  const matched = []
  const excluded = []
  for (const pair of pairs) {
    const { tauri, gpui } = pair
    if (!tauri || !gpui || tauri.status !== 'measured' || gpui.status !== 'measured') {
      excluded.push({ pair: pair.number, reason: 'failed or excluded run' })
      continue
    }
    if (tauri.conditions.targetFragments !== gpui.conditions.targetFragments) {
      excluded.push({ pair: pair.number, reason: 'different fragment counts before targeted Stop' })
      continue
    }
    if (JSON.stringify(tauri.conditions) !== JSON.stringify(gpui.conditions)) {
      excluded.push({ pair: pair.number, reason: 'different power, appearance, motion, scale or active route' })
      continue
    }
    matched.push(pair.number)
    compare(rows, oneSided, pair.number, tauri.metrics, gpui.metrics)
    compare(diagnosticRows, oneSided, pair.number, tauri.diagnostics ?? {}, gpui.diagnostics ?? {})
  }
  // This route rests on a conversation, where no scene moves. The panes route
  // still shows New session when it rests.
  const stillIdle = pairs.some(({ gpui }) => gpui?.route?.name === 'history')
  return {
    matched,
    counts: { attempted: pairs.length, matched: matched.length },
    // Fewer pairs, or an odd number of an alternating order, stay exploratory.
    balanced: matched.length >= 4 && matched.length % 2 === 0,
    excluded,
    // A metric that one client did not produce must not vanish from the result.
    oneSided,
    metrics: describe(rows, stillIdle),
    diagnostics: describe(diagnosticRows, stillIdle)
  }
}

function compare(rows, oneSided, pair, betaValues, candidateValues) {
  for (const key of new Set([...Object.keys(betaValues), ...Object.keys(candidateValues)])) {
    const beta = betaValues[key]
    const candidate = candidateValues[key]
    if (Number.isFinite(beta) && Number.isFinite(candidate)) {
      rows[key] ??= []
      rows[key].push({ pair, beta, candidate, difference: candidate - beta })
    } else if (!key.startsWith('web.') && (Number.isFinite(beta) || Number.isFinite(candidate))) {
      // Only the beta always runs WebKit processes, so their rows are its own.
      oneSided.push({ pair, key, beta: beta ?? null, candidate: candidate ?? null })
    }
  }
}

function describe(rows, stillIdle) {
  const metrics = {}
  for (const [key, values] of Object.entries(rows)) {
    metrics[key] = { values }
    for (const field of ['beta', 'candidate', 'difference'])
      metrics[key][field] = distribution(values.map((v) => v[field]))
    // Frame rate is motion to match and not a cost.
    if (!key.endsWith('framesPerSec')) metrics[key].verdict = verdict(values, rows, key, stillIdle)
  }
  return metrics
}

// A result must hold in every pair, by more than 5% of the beta's value.
const margin = 0.05
function verdict(values, rows, key, stillIdle) {
  const [scope, phase] = key.split('.')
  // Memory and the scripted provider do not follow the frame rate.
  const drawn = !['scene', 'provider'].includes(scope) && !key.endsWith('MiB')
  const motion = rows['scene.' + phase + '.framesPerSec']
  if (drawn && movingPhases.has(phase) && !(phase === 'idle' && stillIdle)) {
    const measured = new Map((motion ?? []).map((row) => [row.pair, row]))
    const missing = values.some(({ pair }) => {
      const row = measured.get(pair)
      return (
        !row || !(row.beta > 0) || !(row.candidate > 0) || !Number.isFinite(row.beta) || !Number.isFinite(row.candidate)
      )
    })
    if (missing) return 'missing motion'
  }
  if (drawn && motion?.some(({ beta, candidate }) => Math.abs(candidate - beta) > beta * margin))
    return 'unequal motion'
  const sides = new Set(
    values.map(({ beta, difference }) =>
      Math.abs(difference) <= Math.abs(beta) * margin ? 'tie' : difference < 0 ? 'win' : 'loss'
    )
  )
  return sides.size === 1 ? [...sides][0] : 'mixed'
}

// Keep app-hidden intervals outside all foreground route and recovery scores.
export function analyzeHidden(record) {
  const phase = record.hidden
  const { samples, dwellMs, cadence, pid, startUs, coalition, power, transitions, restoredAt } = phase
  const reasons = new Set()
  const check = (ok, why) => {
    if (!ok) reasons.add(why)
  }
  const metrics = {}
  const missing = []
  const lasted = samples.at(-1).at - samples[0].at
  check(samples.length === dwellMs / cadence + 1 && Math.abs(lasted - dwellMs) <= cadence, 'short hidden dwell')
  check(
    samples.every((s, i) => !i || (s.at > samples[i - 1].at && s.at - samples[i - 1].at <= 1000)),
    'hidden sampling gap'
  )
  check(
    samples.every((s) => s.hidden && !s.active && s.unlocked),
    'hidden visibility lost'
  )
  check(
    power === record.conditions.power &&
      power !== 'unknown' &&
      samples.every((s) => s.power === power && s.thermal < 2),
    'hidden power or thermal change'
  )
  check(
    coalition &&
      samples.every(
        (s) =>
          s.complete &&
          s.coalition === coalition &&
          s.rows.filter((r) => r.role === 'host').length === 1 &&
          s.rows.some((r) => r.role === 'host' && r.pid === pid && r.startUs === startUs) &&
          s.rows.every(
            (r) => !r.missing && !r.incomplete && r.pid > 0 && r.startUs > 0 && Number.isFinite(r.footprintBytes)
          )
      ),
    'hidden attribution incomplete'
  )
  if (record.client === 'gpui') {
    const end = record.events.find((e) => e.op === 'sleep' && e.at > phase.slotAt)
    check(
      phase.slotAt < samples[0].at &&
        restoredAt < end?.at &&
        end?.state.visible &&
        end.state.active_window &&
        !end.state.session &&
        !end.state.fault &&
        end.state.pages?.children === 0 &&
        end.state.pages?.hosts === 0,
      'hidden interval outside driver sleep'
    )
    // WebKit's GPU helper outlives the last page for about a minute. Accept
    // only the one already seen before the hidden phase. It is still counted.
    const earlier = new Set((record.samples ?? []).flatMap((s) => s.rows.filter(web).map(identity)))
    check(
      ![...transitions, ...samples].some((s) =>
        s.rows.some((r) => web(r) && !(r.role === 'com.apple.WebKit.GPU' && earlier.has(identity(r))))
      ),
      'native WebKit after teardown'
    )
  } else {
    check(
      samples.every(
        (s) =>
          s.rows.some((r) => web(r) && r.pid === record.renderer.webContent) &&
          ['com.apple.WebKit.Networking', 'com.apple.WebKit.GPU'].every((role) => s.rows.some((r) => r.role === role))
      ),
      'beta renderer or helper missing during hidden dwell'
    )
  }
  for (const [name, accept] of Object.entries(groups)) {
    const footprints = samples.map((s) => footprint(s, accept))
    metrics[name + '.hidden.medianMiB'] = distribution(footprints).median
    metrics[name + '.hidden.peakMiB'] = Math.max(...footprints)
    phaseCounters(metrics, missing, name + '.hidden', [samples], accept)
  }
  phase.report = {
    status: reasons.size ? 'excluded' : 'measured',
    reasons: [...reasons],
    missing,
    metrics,
    elapsed: lasted,
    conditions: { ...record.conditions, dwellMs, cadence }
  }
}
