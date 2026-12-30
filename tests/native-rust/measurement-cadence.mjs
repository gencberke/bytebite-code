// Only analyze observations from a separate foreground run. Measuring the
// display link schedules callback opportunities and changes the workload.
export const samplingMs = 3000

function absent(reason) {
  return { status: 'unavailable', reason }
}

export function launchEvidence(record) {
  const usable = record.marks.filter((m) => m.name === 'usable')
  const mark = usable[0]
  const state = mark?.state
  if (
    record.diagnostic ||
    usable.length !== 1 ||
    !state?.visible ||
    !state.active_window ||
    !(state.sidebar_rows > 0) ||
    state.draft_bytes !== 0 ||
    state.fault
  )
    return absent('missing foreground ready state')
  const beta = record.client === 'tauri'
  const ready = beta
    ? state.composerReady === true && state.rowVisible === true && state.engineReady === true
    : record.client === 'gpui' &&
      state.online &&
      state.editor &&
      state.sidebar &&
      state.sidebar_list_renders > 0 &&
      state.session === false &&
      !state.dialog
  if (!ready) return absent('composer, engine or sidebar not verified')
  let host
  for (const sample of record.samples) {
    const hosts = sample.rows.filter((r) => r.role === 'host')
    const row = hosts[0]
    if (
      hosts.length !== 1 ||
      row.missing ||
      row.incomplete ||
      !Number.isSafeInteger(row.startUs) ||
      row.startUs <= 0 ||
      !Number.isSafeInteger(row.pid) ||
      row.pid <= 1 ||
      (host && (host.pid !== row.pid || host.startUs !== row.startUs))
    ) {
      return absent('ambiguous host identity')
    }
    host = row
  }
  // Date.now() and driver SystemTime use Unix epoch milliseconds. Round up
  // the endpoint to account for truncation of the journal timestamp.
  const end = beta ? state.readyAt : mark.at
  const idle = record.marks.find((m) => m.name === 'idle')?.at
  if (
    !host ||
    !Number.isSafeInteger(record.launchAt) ||
    !Number.isSafeInteger(end) ||
    host.startUs / 1000 < record.launchAt ||
    host.startUs / 1000 > end ||
    !Number.isSafeInteger(mark.at) ||
    end < mark.at ||
    !Number.isSafeInteger(idle) ||
    end >= idle
  ) {
    return absent('missing or inconsistent process start or ready clock')
  }
  return {
    status: 'diagnostic',
    clock: 'Unix wall time, assumes no clock adjustment',
    start: 'host PROC_PIDTBSDINFO startUs',
    endpoint: beta ? 'first checked ready WebDriver DOM' : 'ready GPUI driver snapshot',
    hostPid: host.pid,
    upperBoundMs: Math.ceil(end + 1 - host.startUs / 1000)
  }
}

export function cadenceEvidence(record) {
  const unavailable = {
    presentedP95Ms: null,
    submittedP95Ms: null,
    missedFrames: null,
    reason: 'No common submission, presentation or per-frame deadline source.'
  }
  const fail = (reason) => ({ ...absent(reason), frames: unavailable })
  if (!record.frameDiagnostic || record.diagnostic || record.renderProbe?.status !== 'observed') {
    return fail('requires a foreground callback run with valid input and Turn observations')
  }
  if (!['tauri', 'gpui'].includes(record.client) || record.route.warmupRounds !== 1 || record.route.prompts.length < 3)
    return fail('unexpected route')
  const rounds = []
  for (const round of record.route.prompts.keys()) {
    const rows = record.renderRows.filter((r) => r.round === round)
    const [send, key, stop] = rows
    if (
      rows.length !== 3 ||
      send.kind !== 'send' ||
      key.kind !== 'key' ||
      stop.kind !== 'stop' ||
      !rows.every((r) => Number.isFinite(r.witnessMs) && r.inputMs < r.witnessMs && r.witnessMs < r.renderMs) ||
      !(send.renderMs < key.inputMs && key.renderMs < stop.inputMs) ||
      !Array.isArray(key.callbacks) ||
      key.callbacks.length < 2 ||
      key.callbacks.length > 2048 ||
      key.callbackError
    )
      return fail('missing or invalid stream window in round ' + round)
    const ticks = key.callbacks
    const end = key.inputMs + samplingMs
    if (
      ticks.some((t, i) => !Number.isFinite(t) || t <= (i ? ticks[i - 1] : key.inputMs)) ||
      ticks.at(-2) >= end ||
      ticks.at(-1) < end ||
      ticks.at(-1) >= stop.inputMs
    ) {
      return fail('incomplete or out-of-window callback stream in round ' + round)
    }
    // Retain the crossing interval so a long freeze spanning the deadline
    // cannot disappear. Never bridge round boundaries or include warm-up.
    const gaps = ticks
      .slice(1)
      .map((t, i) => t - ticks[i])
      .sort((a, b) => a - b)
    if (round === 0) continue
    rounds.push({
      round,
      inputs: rows.map((row) => ({
        kind: row.kind,
        toWitnessMs: row.witnessMs - row.inputMs,
        toFollowingCallbackMs: row.renderMs - row.inputMs
      })),
      firstCallbackAfterKeyMs: ticks[0] - key.inputMs,
      windowMs: ticks.at(-1) - key.inputMs,
      intervals: gaps.length,
      p95CallbackIntervalMs: gaps[Math.ceil(gaps.length * 0.95) - 1],
      longestCallbackGapMs: gaps.at(-1),
      gapsOver50Ms: gaps.filter((g) => g > 50).length,
      gapsOver100Ms: gaps.filter((g) => g > 100).length,
      gapsOver250Ms: gaps.filter((g) => g > 250).length
    })
  }
  return {
    status: 'diagnostic',
    witness: record.client === 'tauri' ? 'visible DOM at animation callback' : 'clipped GPUI canvas paint',
    source: record.client === 'tauri' ? 'requestAnimationFrame / performance.now()' : 'Window::on_next_frame / Instant',
    frames: unavailable,
    rounds
  }
}
