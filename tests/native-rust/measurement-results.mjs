// Report matched resource phases only. Different event drivers make absolute
// launch and acknowledgement observations useful diagnostics, not A/B scores.
import { checkPaneEvidence, paneMarks } from './measurement-panes.mjs'
import { checkPreviewEvidence, previewMarks } from './measurement-preview.mjs'
import { historyEvidence, historyMarks } from './measurement-history.mjs'
import { cadenceEvidence, launchEvidence } from './measurement-cadence.mjs'
import { renderObservations } from './measurement-paint.mjs'

const mib = 1024 ** 2
const web = (row) => row.role.startsWith('com.apple.WebKit.')
const provider = (row) => row.role === 'provider'
const groups = { app: (row) => !provider(row), provider, web, total: () => true }
const sum = (rows, field) => rows.reduce((n, row) => n + row[field], 0)
const mean = (values) => values.reduce((a, b) => a + b, 0) / values.length
const identity = (r) => [r.pid, r.startUs, r.role].join('/')
const footprint = (sample, accept) => sum(sample.rows.filter(accept), 'footprintBytes') / mib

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

function phaseCounters(metrics, missing, prefix, intervals, accept) {
  // Never subtract across a pause between rounds.
  const elapsedMs = intervals.reduce((ms, rows) => ms + (rows.at(-1).at - rows[0].at), 0)
  for (const [field, metric, multiplier] of [
    ['cpuMs', 'cpuPercent', 100 / elapsedMs],
    ['idleWakeups', 'idleWakeupsPerSec', 1000 / elapsedMs],
    ['interruptWakeups', 'interruptWakeupsPerSec', 1000 / elapsedMs],
    ['energyNj', 'energyJ', 1e-9]
  ]) {
    const values = intervals.map((rows) => counterDelta(rows, accept, field))
    const key = prefix + '.' + metric
    if (elapsedMs > 0 && values.every(Number.isFinite)) metrics[key] = values.reduce((a, b) => a + b, 0) * multiplier
    else missing.push(key)
  }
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
    activeIntervals.push({ name, round, screen, rows })
  }
  record.conditions = { dark, reduce_motion, scale, power: samples[0]?.power, route, workload: record.route }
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

function distribution(values) {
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
    for (const [key, beta] of Object.entries(tauri.metrics)) {
      const candidate = gpui.metrics[key]
      if (!Number.isFinite(beta) || !Number.isFinite(candidate)) continue
      rows[key] ??= []
      rows[key].push({ pair: pair.number, beta, candidate, difference: candidate - beta })
    }
  }
  const metrics = {}
  for (const [key, values] of Object.entries(rows)) {
    metrics[key] = { values }
    for (const field of ['beta', 'candidate', 'difference'])
      metrics[key][field] = distribution(values.map((v) => v[field]))
  }
  return {
    matched,
    counts: { attempted: pairs.length, matched: matched.length },
    excluded,
    metrics
  }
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
  const missing = ['process GPU time unavailable']
  const elapsed = samples.at(-1).at - samples[0].at
  check(samples.length === dwellMs / cadence + 1 && Math.abs(elapsed - dwellMs) <= cadence, 'short hidden dwell')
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
    check(![...transitions, ...samples].some((s) => s.rows.some(web)), 'native WebKit after teardown')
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
    elapsed,
    conditions: { ...record.conditions, dwellMs, cadence }
  }
}
