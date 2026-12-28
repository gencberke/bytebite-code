// Report matched resource phases only. Different event drivers make absolute
// launch and acknowledgement observations useful diagnostics, not A/B scores.
const mib = 1024 ** 2
const web = (row) => row.role.startsWith('com.apple.WebKit.')
const provider = (row) => row.role === 'provider'
const groups = { app: (row) => !provider(row), provider, web, total: () => true }
const sum = (rows, field) => rows.reduce((n, row) => n + row[field], 0)
const mean = (values) => values.reduce((a, b) => a + b, 0) / values.length
const identity = (r) => [r.pid, r.startUs, r.role].join('/')
const footprint = (sample, accept) => sum(sample.rows.filter(accept), 'footprintBytes') / mib

function cpu(samples, accept) {
  // A new PID or a vanished process leaves an unobservable CPU interval.
  // Never turn a reset, new process or missing endpoint into zero CPU.
  const rows = samples.map((s) => s.rows.filter(accept))
  const ids = rows.map((list) => list.map(identity).sort().join(','))
  if (!ids.every((id) => id === ids[0])) return null
  const delta = sum(rows.at(-1), 'cpuMs') - sum(rows[0], 'cpuMs')
  return delta >= 0 ? (100 * delta) / (samples.at(-1).at - samples[0].at) : null
}

export function analyze(record) {
  const byName = Object.fromEntries(record.marks.map((m) => [m.name, m]))
  const { usable, idle, toggle, toggled, stream, stop, interrupted, after30, after60 } = byName
  const reasons = new Set()
  if (record.diagnostic) reasons.add('background diagnostic, no paired score')
  const require = (ok, reason) => {
    if (!ok) reasons.add(reason)
  }
  const points = record.marks.filter((m) => m.at >= idle.at)
  const samples = record.samples.filter((s) => s.at >= idle.at && s.at <= after60.at)
  const all = record.samples.filter((s) => s.at >= usable.at && s.at <= after60.at + 800)
  const { dark, reduce_motion, scale } = idle.state
  record.conditions = { dark, reduce_motion, scale, power: samples[0]?.power }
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
  require(samples.every(
    (s) => s.power !== 'unknown' && s.power === samples[0].power && s.thermal < 2
  ), 'power or thermal state')
  require(samples.every((s, i) => !i || (s.at > samples[i - 1].at && s.at - samples[i - 1].at <= 1000)), 'sampling gap')
  require(!record.sampleErrors.some((e) => e.at >= usable.at && e.at <= after60.at), 'sampler failed')
  require(all.every(
    (s) => s.complete && s.rows.every((r) => !r.missing && !r.incomplete)
  ), 'incomplete process attribution')
  require(new Set(all.map((s) => identity(s.rows.find((r) => r.role === 'host') ?? {}))).size ===
    1, 'host identity changed')
  if (record.client === 'tauri') {
    require(samples.every(
      (s) =>
        s.rows.some((r) => web(r) && r.pid === record.renderer.webContent) &&
        ['com.apple.WebKit.Networking', 'com.apple.WebKit.GPU'].every((role) => s.rows.some((r) => r.role === role))
    ), 'renderer, GPU or network helper missing')
  } else {
    require(!record.samples.some((s) => s.rows.some(web)), 'unexpected WebKit process in candidate coalition')
  }
  const peer = record.peer[0].pid
  const streaming = samples.filter((s) => s.at >= stream.at && s.at <= stop.at)
  require(streaming.every((s) =>
    s.rows.some((r) => provider(r) && r.pid === peer)
  ), 'scripted provider attribution missing')
  record.observations = {
    launchToUsableUpperBoundMs: usable.at - record.launchAt,
    toggleSeriesMs: toggled.at - toggle.at,
    sendToPartialObservedMs: stream.at - byName.send.at,
    stopToInterruptedObservedMs: interrupted.at - stop.at,
    recoveryCheckpointsMs: [after30.at - interrupted.at, after60.at - interrupted.at]
  }
  const metrics = {}
  const missing = []
  for (const [name, accept] of Object.entries(groups)) {
    for (const [phase, from, to] of [
      ['idle', idle, toggle],
      ['toggle', toggle, toggled],
      ['stream', stream, stop],
      ['recovery', interrupted, after60]
    ]) {
      const rows = samples.filter((s) => s.at >= from.at && s.at <= to.at)
      if (rows.length < 5 || rows[0].at > from.at + 1000 || rows.at(-1).at < to.at - 1000) {
        reasons.add('insufficient ' + phase + ' coverage')
        continue
      }
      const values = rows.map((s) => footprint(s, accept))
      metrics[name + '.' + phase + '.peakMiB'] = Math.max(...values)
      metrics[name + '.' + phase + '.meanMiB'] = mean(values)
      const key = name + '.' + phase + '.cpuPercent'
      const value = cpu(rows, accept)
      if (Number.isFinite(value)) metrics[key] = value
      else missing.push(key)
    }
    if (samples.length) metrics[name + '.peakMiB'] = Math.max(...samples.map((s) => footprint(s, accept)))
    for (const n of [30, 60]) {
      const target = interrupted.at + n * 1000
      const nearest = all.reduce(
        (best, s) => (!best || Math.abs(s.at - target) < Math.abs(best.at - target) ? s : best),
        null
      )
      if (!nearest || Math.abs(nearest.at - target) > 750) reasons.add('missing recovery checkpoint')
      else metrics[name + '.after' + n + 'MiB'] = footprint(nearest, accept)
    }
  }
  record.metrics = metrics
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
    if (JSON.stringify(tauri.conditions) !== JSON.stringify(gpui.conditions)) {
      excluded.push({ pair: pair.number, reason: 'different power, appearance, motion or scale' })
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
