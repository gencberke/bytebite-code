import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { until } from './codex-app.mjs'

const run = promisify(execFile)
const cpuMilliseconds = (time) => time.split(':').reduce((total, value) => total * 60 + Number(value), 0) * 1000
const processIdentities = new WeakMap()

/** Attribute only the exact host and WKWebView WebContent getter PID. */
export async function withHistoryResources(app, body, sampleCounters, { firstWindow = false } = {}) {
  const browser = app.browser
  const samples = []
  let sampling
  let sampleError
  const sample = async (checkpoint) => {
    const identity = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(
      identity.valid && identity.webContent > 0 && identity.host !== identity.webContent,
      'exact WebContent attribution available'
    )
    const { stdout } = await run('/bin/ps', [
      '-p',
      `${identity.host},${identity.webContent}`,
      '-o',
      'pid=,rss=,pcpu=,time=,lstart=,comm='
    ])
    const processes = stdout
      .trim()
      .split('\n')
      .map((line) => {
        const [pid, kib, cpu, time, ...parts] = line.trim().split(/\s+/)
        const started = parts.slice(0, 5).join(' ')
        const command = parts.slice(5).join(' ')
        const role = Number(pid) === identity.host ? 'host' : 'webContent'
        if (role === 'webContent')
          assert.ok(command.includes('WebContent'), 'getter identifies a real WebContent process')
        return {
          pid: Number(pid),
          role,
          started,
          rssBytes: Number(kib) * 1024,
          psCpuPercent: Number(cpu),
          cpuMilliseconds: cpuMilliseconds(time)
        }
      })
    assert.equal(processes.length, 2, 'both exact processes sampled')
    const observed = Object.fromEntries(processes.map(({ role, pid, started }) => [role, { pid, started }]))
    assert.equal(observed.host?.pid, identity.host, 'sampled the named host process')
    assert.equal(observed.webContent?.pid, identity.webContent, 'sampled the named WebContent process')
    // Baseline and return samples may belong to separate phases of the same window.
    const pinned = processIdentities.get(browser)
    if (pinned) assert.deepEqual(observed, pinned, 'native process identity changed within the WebDriver session')
    else processIdentities.set(browser, observed)
    const cache = await browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__?.())
    const counters = sampleCounters ? await sampleCounters(identity) : undefined
    samples.push({
      elapsedMs: performance.now() - start,
      processes,
      cache,
      counters,
      ...(checkpoint ? { checkpoint } : {})
    })
  }
  await until(async () => {
    try {
      return JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8')).valid
    } catch {
      return false
    }
  }, 'native renderer process identity')
  const start = performance.now()
  await sample()
  const timer = setInterval(() => {
    if (sampling || sampleError) return
    sampling = sample()
      .catch((error) => {
        sampleError = error
      })
      .finally(() => {
        sampling = undefined
      })
  }, 500)
  // A fast disclosure can open and close between periodic samples.
  const sampleOpenState = async (checkpoint) => {
    await sampling
    sampling = sample(checkpoint).finally(() => {
      sampling = undefined
    })
    await sampling
  }
  const finish = async () => {
    clearInterval(timer)
    await sampling
    if (sampleError) throw sampleError
    await sample()
    app.result.resources = {
      intervalMs: 500,
      ...(firstWindow ? { through: 'first window before restart or scenario completion' } : {}),
      attribution: 'acceptance-only exact WKWebView getter; guarded int signature; host + WebContent only',
      limits:
        'RSS is resident memory, not heap or physical footprint; ps CPU is sampled. Networking/GPU and other browser processes excluded. Allocator release need not return RSS immediately.',
      samples,
      peakRssBytes: Object.fromEntries(
        ['host', 'webContent'].map((role) => [
          role,
          Math.max(...samples.flatMap((s) => s.processes.filter((p) => p.role === role).map((p) => p.rssBytes)))
        ])
      ),
      peakRetainedBytes: Math.max(...samples.map((s) => s.cache?.bytes ?? 0)),
      peakRetainedEntries: Math.max(...samples.map((s) => s.cache?.entries ?? 0))
    }
  }
  // A deliberate restart ends this pair of process identities. Finish the sample
  // before teardown while allowing the case to verify the restored window.
  let finished
  const finishOnce = () => (finished ??= finish())
  if (firstWindow) app.beforeWindowClose = finishOnce
  try {
    return await body(app, sampleOpenState)
  } finally {
    if (firstWindow) delete app.beforeWindowClose
    await finishOnce()
  }
}
