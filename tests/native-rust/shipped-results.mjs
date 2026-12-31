// Resource figures of two shipped apps, phase by phase. A phase that is invalid
// for one app is left out for both, and a loss is listed as plainly as a win.
import { distribution } from './measurement-results.mjs'

const mib = 1024 ** 2
const provider = (row) => row.role === 'provider'
const host = (row) => row.role === 'host'
export const groups = {
  app: (row) => !provider(row),
  host,
  helpers: (row) => !host(row) && !provider(row),
  provider,
  total: () => true
}
const identity = (row) => [row.pid, row.startUs].join('/')
const present = (sample, accept) => sample.rows.filter((row) => accept(row) && !row.missing)
const sum = (rows, field) => rows.reduce((total, row) => total + (row[field] ?? 0), 0)

/**
 * What a group of processes used between the first and last sample. A process
 * that starts inside the phase counts from zero. One that ends loses what it
 * used after its last sample, so `ended` marks the figure as a lower bound.
 */
export function used(samples, accept, field, fromStart = false) {
  const first = new Map()
  const last = new Map()
  let recorded = false
  let ended = 0
  for (const sample of samples) {
    for (const row of present(sample, accept)) {
      const id = identity(row)
      if (field in row) recorded = true
      const value = row[field] ?? 0
      if (last.has(id) && value < last.get(id)) return { value: null, ended }
      if (!first.has(id)) first.set(id, fromStart || row.startUs / 1000 >= samples[0].at ? 0 : value)
      last.set(id, value)
    }
  }
  const alive = new Set(present(samples.at(-1), accept).map(identity))
  let value = 0
  for (const [id, end] of last) {
    value += end - first.get(id)
    if (!alive.has(id)) ended++
  }
  // An absent group used nothing. A counter that no process offers is unknown.
  return { value: recorded || !last.size ? value : null, ended }
}

const counters = [
  ['cpuMs', 'cpuPercent', (n, ms) => (100 * n) / ms],
  ['cycles', 'megacyclesPerSec', (n, ms) => n / 1e3 / ms],
  ['instructions', 'megainstructionsPerSec', (n, ms) => n / 1e3 / ms],
  ['energyNj', 'energyJ', (n) => n / 1e9],
  ['energyNj', 'powerMw', (n, ms) => n / 1e3 / ms],
  ['gpuNs', 'gpuMsPerSec', (n, ms) => n / 1e3 / ms],
  ['idleWakeups', 'idleWakeupsPerSec', (n, ms) => (1000 * n) / ms],
  ['interruptWakeups', 'interruptWakeupsPerSec', (n, ms) => (1000 * n) / ms],
  ['diskReadBytes', 'diskReadKiB', (n) => n / 1024],
  ['diskWriteBytes', 'diskWriteKiB', (n) => n / 1024],
  ['logicalWriteBytes', 'logicalWriteKiB', (n) => n / 1024]
]

const within = (record, { from, to }) => record.samples.filter((s) => s.at >= from && s.at <= to)

/** Work of everything outside the measured app, in percent of one core. */
function background(samples, ms) {
  const delta = (field) => samples.at(-1).device[field] - samples[0].device[field]
  const own = used(samples, groups.total, 'cpuMs').value
  return (100 * (delta('busyMs') - (delta('windowServerCpuMs') || 0) - own)) / ms
}

export function phaseProblems(record, phase, limits) {
  const samples = within(record, phase)
  const problems = [...(phase.problems ?? [])]
  const check = (ok, why) => {
    if (!ok) problems.push(why)
  }
  if (samples.length < 5) return [...problems, 'too few samples']
  check(
    samples.every((s, i) => !i || s.at - samples[i - 1].at <= 1500),
    'sampling gap'
  )
  check(samples[0].at - phase.from <= 1500 && phase.to - samples.at(-1).at <= 1500, 'phase not covered')
  check(
    samples.every((s) => s.complete && s.rows.filter((r) => host(r) && !r.missing).length === 1),
    'incomplete process list'
  )
  check(!samples.some((s) => s.rows.some((r) => r.incomplete)), 'incomplete process tree')
  check(!record.sampleErrors.some((e) => e.at >= phase.from && e.at <= phase.to), 'sampler failed')
  check(
    samples.every((s) => s.unlocked),
    'screen locked or asleep'
  )
  check(
    samples.every((s) => s.power === 'AC Power' && !s.device.lowPower),
    'not on AC power or in low power mode'
  )
  check(
    samples.every((s) => s.thermal === 0),
    'thermal limit'
  )
  // Launch and return start before the window can be in front.
  const settled = samples.filter((s) => s.at >= phase.from + (phase.arrivesMs ?? 0))
  const expected = { front: [true, false], behind: [false, false], hidden: [false, true] }[phase.expect]
  check(
    settled.length > 0 && settled.every((s) => s.active === expected[0] && s.hidden === expected[1]),
    'window was not ' + phase.expect
  )
  const other = background(samples, samples.at(-1).at - samples[0].at)
  check(other <= limits.backgroundPercent, 'other work on the Mac used ' + Math.round(other) + '% of a core')
  if (phase.input) {
    const { sent, expected: planned, stopped, latestMs } = phase.input
    check(!stopped && sent === planned, 'input stopped: ' + (stopped ?? 'incomplete'))
    check(!(latestMs > 100), 'input ran late')
  }
  return problems
}

export function phaseMetrics(record, phase) {
  const samples = within(record, phase)
  // A launch has no sample before the process exists.
  const fromStart = phase.name === 'launch'
  const ms = samples.at(-1).at - (fromStart ? phase.from : samples[0].at)
  const metrics = {}
  const missing = []
  const lowerBounds = []
  for (const [group, accept] of Object.entries(groups)) {
    const put = (name, value) => {
      metrics[phase.name + '.' + group + '.' + name] = value
    }
    for (const [field, name, convert] of counters) {
      const { value, ended } = used(samples, accept, field, fromStart)
      if (value === null) missing.push(phase.name + '.' + group + '.' + name)
      else put(name, convert(value, ms))
      if (ended && field === 'cpuMs') lowerBounds.push({ group, processes: ended })
    }
    const each = (read) => distribution(samples.map((s) => read(present(s, accept))))
    const memory = each((rows) => sum(rows, 'footprintBytes') / mib)
    put('footprintMedianMiB', memory.median)
    put('footprintPeakMiB', memory.max)
    const threads = each((rows) => sum(rows, 'threads'))
    put('threadsMedian', threads.median)
    put('threadsPeak', threads.max)
    const processes = each((rows) => rows.length)
    put('processesMedian', processes.median)
    put('processesPeak', processes.max)
  }
  const device = (name, value) => {
    if (Number.isFinite(value)) metrics[phase.name + '.device.' + name] = value
  }
  const span = samples.at(-1).at - samples[0].at
  const change = (field) => samples.at(-1).device[field] - samples[0].device[field]
  device('compositorCpuPercent', (100 * change('windowServerCpuMs')) / span)
  device('compositorGpuMsPerSec', change('windowServerGpuNs') / 1e3 / span)
  device('wholeMacCpuPercent', (100 * change('busyMs')) / span)
  const mean = (field) => samples.reduce((total, s) => total + s.device[field], 0) / samples.length
  device('wholeMacGpuPercent', mean('gpuPercent'))
  device('wholeMacWatts', mean('systemWatts'))
  return { metrics, missing, lowerBounds, otherWorkPercent: background(samples, span) }
}

const scenePhases = new Set(['launch', 'newSession', 'typing'])
const sceneDrawingMetrics = new Set([
  'cpuPercent',
  'megacyclesPerSec',
  'megainstructionsPerSec',
  'energyJ',
  'powerMw',
  'gpuMsPerSec',
  'idleWakeupsPerSec',
  'interruptWakeupsPerSec',
  'compositorCpuPercent',
  'compositorGpuMsPerSec',
  'wholeMacCpuPercent',
  'wholeMacGpuPercent',
  'wholeMacWatts'
])
const liveRawTotalMetrics = new Set(['energyJ', 'diskReadKiB', 'diskWriteKiB', 'logicalWriteKiB'])

/**
 * Replies differ in length and thinking time, so price streaming strictly from
 * samples between firstOutputAt and settledAt, and price pre-output waiting
 * separately from samples between phase.from and firstOutputAt.
 */
export function replyCosts(record, phase) {
  const { turn } = phase
  const samples = within(record, phase)
  const metrics = {}
  if (!turn?.firstOutputAt || !turn?.settledAt || samples.length < 2) return metrics
  const fields = [
    ['cpuMs', 'cpuMs', 1],
    ['cycles', 'megacycles', 1e-6],
    ['energyNj', 'millijoules', 1e-6],
    ['gpuNs', 'gpuMs', 1e-6]
  ]
  const streamSamples = samples.filter((s) => s.at >= turn.firstOutputAt && s.at <= turn.settledAt)
  const streamSeconds = streamSamples.length >= 2 ? (streamSamples.at(-1).at - streamSamples[0].at) / 1000 : 0
  if (streamSeconds > 0 && turn.characters > 0) {
    const fullStreamingSec = (turn.settledAt - turn.firstOutputAt) / 1000
    const coverage = fullStreamingSec > 0 ? fullStreamingSec / streamSeconds : 1
    for (const [group, accept] of Object.entries(groups)) {
      for (const [field, name, scale] of fields) {
        const { value } = used(streamSamples, accept, field)
        if (value === null) continue
        metrics['reply.' + group + '.' + name + 'PerStreamingSec'] = (value * scale) / streamSeconds
        metrics['reply.' + group + '.' + name + 'Per1000Chars'] = (1000 * value * scale * coverage) / turn.characters
      }
    }
  }
  const waitSamples = samples.filter((s) => s.at >= phase.from && s.at <= turn.firstOutputAt)
  const waitSeconds = waitSamples.length >= 2 ? (waitSamples.at(-1).at - waitSamples[0].at) / 1000 : 0
  if (waitSeconds > 0) {
    for (const [group, accept] of Object.entries(groups)) {
      for (const [field, name, scale] of fields) {
        const { value } = used(waitSamples, accept, field)
        if (value === null) continue
        metrics['reply.' + group + '.' + name + 'PerWaitSec'] = (value * scale) / waitSeconds
      }
    }
  }
  return metrics
}

export function analyzeRun(record, limits) {
  record.results = {}
  for (const phase of record.phases) {
    const problems = phaseProblems(record, phase, limits)
    const result = (record.results[phase.name] = { problems })
    if (problems.length) continue
    Object.assign(result, phaseMetrics(record, phase))
    if (phase.name === 'reply') Object.assign(result.metrics, replyCosts(record, phase))
  }
}

// The rule of the driver measurement: more than 5% in every pair, or no result.
const margin = 0.05
export function verdict(values) {
  const sides = new Set(
    values.map(({ beta, candidate }) =>
      Math.abs(candidate - beta) <= Math.abs(beta) * margin ? 'tie' : candidate < beta ? 'win' : 'loss'
    )
  )
  return sides.size === 1 ? [...sides][0] : 'mixed'
}

function metricScope(key, mode) {
  if (key === 'launch.windowOnScreenMs') return 'info'
  if (key.startsWith('size.')) return 'scored'
  const [phase, group, metric] = key.split('.')
  if (group === 'host' || group === 'helpers' || group === 'device') return 'breakdown'
  if (metric === 'processesMedian' || metric === 'processesPeak') return 'breakdown'
  if (group === 'provider') {
    if (mode === 'live' && (phase === 'reply' || phase === 'stoppedReply') && liveRawTotalMetrics.has(metric))
      return 'live-raw-total'
    return 'provider'
  }
  if (scenePhases.has(phase) && sceneDrawingMetrics.has(metric)) return 'motion-unverified'
  if (mode === 'live' && (phase === 'reply' || phase === 'stoppedReply') && liveRawTotalMetrics.has(metric))
    return 'live-raw-total'
  return 'scored'
}

/** `fixed` holds size figures, which do not change between runs. */
export function summarizeShipped(pairs, fixed = {}, options = {}) {
  const mode = options.mode ?? pairs.find((p) => p.tauri?.mode || p.gpui?.mode)?.tauri?.mode ?? 'scripted'
  const rows = {}
  const add = (key, pair, beta, candidate) => {
    if (Number.isFinite(beta) && Number.isFinite(candidate)) (rows[key] ??= []).push({ pair, beta, candidate })
  }
  const excluded = []
  const oneSided = []
  for (const { number, tauri, gpui } of pairs) {
    const same = JSON.stringify(tauri?.conditions) === JSON.stringify(gpui?.conditions)
    if (!tauri?.results || !gpui?.results || tauri.error || gpui.error || !same) {
      excluded.push({ pair: number, phase: 'all', reason: same ? 'failed run' : 'different conditions' })
      continue
    }
    const names = new Set([...Object.keys(tauri.results), ...Object.keys(gpui.results)])
    for (const name of names) {
      const [beta, candidate] = [tauri.results[name], gpui.results[name]]
      const why = { beta: beta?.problems ?? ['missing'], candidate: candidate?.problems ?? ['missing'] }
      if (why.beta.length || why.candidate.length) {
        excluded.push({ pair: number, phase: name, ...why })
        continue
      }
      if (name === 'launch') add('launch.windowOnScreenMs', number, tauri.windowMs, gpui.windowMs)
      for (const key of new Set([...Object.keys(beta.metrics), ...Object.keys(candidate.metrics)])) {
        const [a, b] = [beta.metrics[key], candidate.metrics[key]]
        if (Number.isFinite(a) !== Number.isFinite(b))
          oneSided.push({ pair: number, key, beta: a ?? null, candidate: b ?? null })
        add(key, number, a, b)
      }
    }
  }
  for (const [key, { beta, candidate }] of Object.entries(fixed)) add(key, 0, beta, candidate)
  const scopes = {}
  const metrics = Object.fromEntries(
    Object.entries(rows).map(([key, values]) => {
      const scope = (scopes[key] = metricScope(key, mode))
      const result =
        scope === 'scored' || scope === 'provider'
          ? verdict(values)
          : scope === 'motion-unverified'
            ? 'motion not verified'
            : scope === 'live-raw-total'
              ? 'live length varies'
              : scope
      return [
        key,
        {
          beta: distribution(values.map((v) => v.beta)),
          candidate: distribution(values.map((v) => v.candidate)),
          verdict: result,
          values
        }
      ]
    })
  )
  const named = (scope, wanted) =>
    Object.keys(metrics).filter((key) => scopes[key] === scope && metrics[key].verdict === wanted)
  return {
    pairs: pairs.length,
    mode,
    // An odd or single order favours whichever app went first.
    balanced: pairs.length >= 2 && pairs.length % 2 === 0 && !excluded.length,
    verdicts: {
      win: named('scored', 'win'),
      loss: named('scored', 'loss'),
      tie: named('scored', 'tie'),
      mixed: named('scored', 'mixed')
    },
    providerVerdicts: {
      win: named('provider', 'win'),
      loss: named('provider', 'loss'),
      tie: named('provider', 'tie'),
      mixed: named('provider', 'mixed')
    },
    excluded,
    oneSided,
    metrics
  }
}

const show = (n) => (Math.abs(n) >= 100 ? n.toFixed(0) : Math.abs(n) >= 10 ? n.toFixed(1) : n.toFixed(2))

export function table(summary, { labels, turns }) {
  const { verdicts, providerVerdicts, metrics } = summary
  const lines = [
    '# Shipped apps compared',
    '',
    'Lower is better in every row. Win and loss are from the Rust app’s side and hold in every pair by more than 5%.',
    'Only `app`, `total` and bundle size rows enter the headline verdicts; `provider` rows are tallied separately, and `host`, `helpers`, process counts and `device` rows are unscored breakdowns.',
    'Scene phases (`launch`, `newSession`, `typing`) cannot verify scene frame rate without a driver and mark drawing costs as `motion not verified`.',
    '`launch.windowOnScreenMs` measures the first visible window (which may still be blank), not time until usable.',
    '',
    `${summary.pairs} pairs, ${summary.balanced ? 'balanced and complete' : 'exploratory: see the excluded phases'}.`,
    `Wins ${verdicts.win.length}, losses ${verdicts.loss.length}, ties ${verdicts.tie.length}, mixed ${verdicts.mixed.length}.`,
    ...(providerVerdicts
      ? [
          `Provider: wins ${providerVerdicts.win.length}, losses ${providerVerdicts.loss.length}, ties ${providerVerdicts.tie.length}, mixed ${providerVerdicts.mixed.length}.`
        ]
      : []),
    '',
    '## Losses',
    '',
    ...(verdicts.loss.length ? verdicts.loss.map((key) => '- ' + key) : ['None.']),
    '',
    '## Excluded for both apps',
    '',
    ...(summary.excluded.length ? summary.excluded.map((row) => '- ' + JSON.stringify(row)) : ['None.']),
    '',
    '## Every metric',
    '',
    `| Metric | ${labels.tauri} | ${labels.gpui} | Change | Verdict | Runs |`,
    '| --- | ---: | ---: | ---: | --- | ---: |'
  ]
  for (const [key, { beta, candidate, verdict: result, values }] of Object.entries(metrics)) {
    const change = beta.median ? Math.round((100 * (candidate.median - beta.median)) / beta.median) + '%' : '–'
    lines.push(
      `| ${key} | ${show(beta.median)} | ${show(candidate.median)} | ${change} | ${result} | ${values.length} |`
    )
  }
  lines.push('', '## Replies', '', '| Pair | App | Reply | State | Seconds | Streaming seconds | Characters | Tokens |')
  lines.push('| --- | --- | --- | --- | ---: | ---: | ---: | --- |')
  for (const { pair, client, name, turn } of turns)
    lines.push(
      `| ${pair} | ${labels[client]} | ${name} | ${turn.status} | ${show((turn.settledAt - turn.startedAt) / 1000)} | ` +
        `${turn.firstOutputAt ? show((turn.settledAt - turn.firstOutputAt) / 1000) : '–'} | ${turn.characters} | ` +
        `${turn.tokens ? JSON.stringify(turn.tokens) : 'not reported'} |`
    )
  return lines.join('\n') + '\n'
}
