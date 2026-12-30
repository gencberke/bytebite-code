/**
 * A ByteBite Code window for GEN-62 measurement runs: the ordinary native CodexApp on
 * the staged measurement build, with the host's measure recording switched on,
 * the Codex wire trace off (it writes every frame to disk) and the launch moment
 * kept, so host events can be put on one clock with the WebDriver side.
 */
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { CodexApp, jsonLines, until } from './codex-app.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { installProbe, probeRecord } from './measurement-page.mjs'

export class MeasuredApp extends CodexApp {
  constructor({ service, binary, root, id, scenario = 'ordinary', workspace, pageProbe = true }) {
    // startWdioSession launches the host; keep the moment just before it.
    const timed = {
      ...service,
      startWdioSession: async (...args) => {
        this.launchAt = Date.now()
        const browser = await service.startWdioSession(...args)
        this.sessionAt = Date.now()
        // Keep the handle for measure() cleanup even if the launch probe fails.
        this.browser = browser
        if (this.onSession) this.firstLook = await this.onSession(browser)
        return browser
      }
    }
    super(timed, binary, root, id, scenario)
    this.measureDir = join(this.output, 'measure')
    this.environment = { BYTEBITE_CODE_MEASURE_DIR: this.measureDir }
    this.traceCodex = false
    this.pageProbe = pageProbe
    if (workspace) this.workspace = workspace
  }
  /** Copy a generated store into this window's private data folder. */
  async useStore(store) {
    await mkdir(this.dataDir, { recursive: true })
    await cp(store, this.dataDir, { recursive: true })
  }
  /** The scripted peer resumes generated Session `n` from provider conversation `generated-n`. */
  async allowResume(count) {
    await mkdir(this.control, { recursive: true })
    for (let index = 0; index < count; index++)
      await writeFile(join(this.control, `conversation-generated-${index}`), this.workspace)
  }
  async open() {
    await super.open()
    if (this.pageProbe) await installProbe(this.browser)
  }
  async peerJournal() {
    return jsonLines(join(this.control, 'peer.jsonl'))
  }
  async waitForPeer(stage, count = 1, timeout = 60000) {
    return until(
      async () => (await this.peerJournal()).filter((record) => record.stage === stage).length >= count,
      `${count} scripted peer ${stage} record(s)`,
      timeout
    )
  }
  async latestStatus() {
    return (await this.browser.$$('[data-turn-status]')).at(-1)?.getAttribute('data-turn-status')
  }
  /**
   * Read the engine aggregates and the page probe, quit, then read the host's
   * events (flushed at shutdown) and its final aggregates.
   */
  async finish() {
    this.aggregates = await this.browser.execute(() => window.__TAURI_INTERNALS__.invoke('measure_take'))
    if (this.pageProbe) this.probe = await probeRecord(this.browser)
    await this.close()
    this.events = await jsonLines(join(this.measureDir, 'events.jsonl'))
    this.shutdownAggregates = JSON.parse(
      await readFile(join(this.measureDir, 'aggregates.json'), 'utf8').catch(() => 'null')
    )
    return this
  }
  /** Run `body` in an open window and always quit it; failures keep a screenshot. */
  async measure(body) {
    try {
      await this.open()
      const value = await body(this)
      await this.finish()
      return value
    } catch (error) {
      if (this.browser) await this.capture('failure').catch(() => {})
      throw error
    } finally {
      if (this.browser)
        await this.close().catch(async () => {
          await this.service.cleanupWdioSession(this.browser).catch(() => {})
          this.browser = undefined
        })
    }
  }
}

/** Index host events by name; `first` and `all` filter by fields such as commandId or turnId. */
export function hostEvents(events) {
  const matches = (event, where) => Object.entries(where).every(([key, value]) => event[key] === value)
  return {
    first: (name, where = {}, after = -Infinity) =>
      events.find((event) => event.event === name && event.at >= after && matches(event, where)),
    all: (name, where = {}) => events.filter((event) => event.event === name && matches(event, where))
  }
}

/** Lock and commit numbers in milliseconds, for every workload's record. */
export function lockMetrics(aggregates) {
  if (!aggregates) return {}
  const ms = (us) => us / 1000
  return {
    'lock.holdP99Ms': ms(aggregates.lockAll.holdP99Us),
    'lock.holdMaxMs': ms(aggregates.lockAll.holdMaxUs),
    'lock.waitP99Ms': ms(aggregates.lockAll.waitP99Us),
    'lock.waitMaxMs': ms(aggregates.lockAll.waitMaxUs),
    'commit.p99Ms': ms(aggregates.commit.p99Us),
    'commit.maxMs': ms(aggregates.commit.maxUs)
  }
}

/** The slowest lock sites by maximum hold, for the ranked list. */
export function slowestLockSites(aggregates, count = 5) {
  if (!aggregates) return []
  return Object.entries(aggregates.lock)
    .map(([site, summary]) => ({ site, ...summary }))
    .sort((a, b) => b.holdMaxUs - a.holdMaxUs)
    .slice(0, count)
}

/** Several windows in one run: the worst lock and commit figure of any of them. */
export function worstLockMetrics(apps) {
  const merged = {}
  for (const app of apps)
    for (const [key, value] of Object.entries(lockMetrics(app.aggregates)))
      merged[key] = Math.max(merged[key] ?? 0, value)
  return merged
}

const rssOf = (sample, role) => sample.processes.find((process) => process.role === role).rssBytes

/**
 * After a workload, watch host and WebContent RSS for `windowMs` with the
 * existing sampler (ps every 500 ms) and give, per process, the first time it
 * is back within `tolerance` of `before`, or no time and the last value. The
 * kept curve has one sample per `everyMs`.
 */
export async function rssReturn(app, before, { windowMs = 60000, everyMs = 2000, tolerance = 0.1 } = {}) {
  await withHistoryResources(app, () => sleep(windowMs))
  const samples = app.result.resources.samples
  const result = { windowMs, tolerance, curve: [] }
  let next = 0
  for (const sample of samples)
    if (sample.elapsedMs >= next || sample === samples.at(-1)) {
      result.curve.push({
        elapsedMs: Math.round(sample.elapsedMs),
        host: rssOf(sample, 'host'),
        webContent: rssOf(sample, 'webContent')
      })
      next = sample.elapsedMs + everyMs
    }
  for (const role of ['host', 'webContent']) {
    const back = samples.find((sample) => rssOf(sample, role) <= before[role] * (1 + tolerance))
    result[role] = {
      before: before[role],
      returnMs: back ? Math.round(back.elapsedMs) : null,
      last: rssOf(samples.at(-1), role),
      outcome: back ? 'returned' : `not within ${windowMs / 1000} s`
    }
  }
  return result
}

/** Metrics of an RSS return under `prefix`: time back within tolerance and last/before. */
export function rssReturnMetrics(prefix, result) {
  const metrics = {}
  for (const role of ['host', 'webContent']) {
    const entry = result[role]
    if (entry.returnMs !== null) metrics[`${prefix}.${role}ReturnMs`] = entry.returnMs
    metrics[`${prefix}.${role}LastRatio`] = entry.last / entry.before
  }
  return metrics
}
