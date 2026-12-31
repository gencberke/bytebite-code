import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { pageWindow, hostWindow } from './window-visibility.mjs'

const roles = ['host', 'webContent', 'webkitGpu', 'network']
const sum = (sample, key) => roles.reduce((total, role) => total + sample[role][key], 0)
export const power = () => execFileSync('/usr/bin/pmset', ['-g', 'batt'], { encoding: 'utf8' }).split("'")[1]

// A covered WebView can fail the ordinary visibility wait before the workload
// gets control. Activate only this fixture, before that wait and before sampling.
export function focusAtLaunch(app, root, binary) {
  app.onSession = async (browser) => {
    await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid)
    await focusWindow(browser, app.control, root, ids.host, binary)
    return ids
  }
}

async function focusWindow(browser, control, root, host, binary) {
  if ((await pageWindow(browser)).focused) return
  await hostWindow(control, 'restore')
  if ((await pageWindow(browser)).focused) return
  await yieldMeasurementFocus(root, host, binary)
  await until(async () => (await pageWindow(browser)).focused, 'focused measurement window', 5000)
}

// AppKit may refuse foreground activation from a background terminal. Use
// the temporary focus app only before a workload or after its last sample.
export async function yieldMeasurementFocus(root, host, binary, startUs) {
  const bundle = await buildFocusApp(root)
  const args = [String(host), binary]
  if (startUs !== undefined) args.push(String(startUs))
  execFileSync('/usr/bin/open', ['-n', '-W', bundle, '--args', ...args], { timeout: 10000 })
}

/** Keep the temporary app in front for `ms`, then give the focus back. */
export async function holdMeasurementFocus(root, host, binary, startUs, ms) {
  const bundle = await buildFocusApp(root)
  const args = [host, binary, startUs, ms].map(String)
  const child = spawn('/usr/bin/open', ['-n', '-W', bundle, '--args', ...args], {
    stdio: 'ignore',
    timeout: ms + 10000
  })
  await once(child, 'spawn')
  return once(child, 'close')
}

export async function buildFocusApp(root) {
  const bundle = join(root, 'MeasureFocus.app')
  const contents = join(bundle, 'Contents')
  const executable = join(contents, 'MacOS', 'MeasureFocus')
  if (existsSync(executable)) return bundle
  await mkdir(join(contents, 'MacOS'), { recursive: true })
  await writeFile(
    join(contents, 'Info.plist'),
    `<plist version="1.0"><dict>
    <key>CFBundleIdentifier</key><string>local.bytebite.measure.focus</string>
    <key>CFBundleExecutable</key><string>MeasureFocus</string>
    <key>CFBundlePackageType</key><string>APPL</string></dict></plist>`
  )
  execFileSync('xcrun', [
    'clang',
    '-fobjc-arc',
    '-framework',
    'AppKit',
    '-framework',
    'CoreGraphics',
    fileURLToPath(new URL('./measurement-focus.m', import.meta.url)),
    '-o',
    executable
  ])
  return bundle
}

export async function watchFocus(browser) {
  await browser.execute(() => {
    window.__measureFocusLost = !document.hasFocus() || document.hidden
    const lost = () => {
      window.__measureFocusLost = true
    }
    window.addEventListener('blur', lost)
    document.addEventListener('visibilitychange', lost)
  })
}

export async function sampleWindow(sample, ids, name, ms, body) {
  const samples = []
  const capture = async () => samples.push({ at: Date.now(), ...(await sample({ ...ids, sidebar: true })) })
  await capture()
  const start = samples[0].at
  let failure
  const stop = new AbortController()
  const loop = (async () => {
    while (!stop.signal.aborted) {
      await sleep(Math.max(0, samples.at(-1).at + 500 - Date.now()), undefined, { signal: stop.signal })
      await capture()
    }
  })().catch((error) => {
    if (error.name !== 'AbortError') failure = error
  })
  let info, activeEnd
  try {
    info = await body()
    activeEnd = Date.now()
    await sleep(Math.max(0, start + ms - activeEnd))
  } finally {
    stop.abort()
    await loop
  }
  if (failure) throw failure
  const end = Date.now()
  return { name, start, activeEnd, end, samples, info }
}

// A phase includes a fixed observation window. Only the active scroll interval
// contributes to scroll CPU, so fast runs do not benefit from longer idle tails.
export function windowMetrics(phases) {
  const metrics = {}
  const first = phases[0].samples[0]
  for (const { name, samples, info, activeEnd, start, end } of phases) {
    const put = (key, value) => {
      metrics[name + '.' + key] = value
    }
    let previous = start
    for (const sample of samples) {
      assert.ok(!sample.ambiguous && sample.at - previous <= 1000, 'Ambiguous processes or sample gap')
      previous = sample.at
      for (const role of roles) {
        assert.ok(sample[role]?.pid > 0 && sample[role].pid === first[role]?.pid, 'Missing or changed ' + role)
      }
    }
    assert.ok(samples.length >= 2 && end - previous <= 1000, 'Incomplete phase coverage')
    const footprints = samples.map((s) => sum(s, 'footprintBytes'))
    put('peakBytes', Math.max(...footprints))
    put('webRssPeakBytes', Math.max(...samples.map((s) => s.webContent.rssBytes)))
    const a = samples[0]
    const b = info ? samples.filter((s) => s.at <= activeEnd).at(-1) : samples.at(-1)
    assert.ok(b && b.at > a.at)
    put('cpuPercent', (100 * (sum(b, 'cpuMs') - sum(a, 'cpuMs'))) / (b.at - a.at))
    put('idleWakeupsPerSec', (1000 * (sum(b, 'idleWakeups') - sum(a, 'idleWakeups'))) / (b.at - a.at))
    if (name.startsWith('recovery')) {
      const tail = samples
        .filter((s) => end - s.at <= 5000)
        .map((s) => sum(s, 'footprintBytes'))
        .sort((a, b) => a - b)
      const mid = Math.floor(tail.length / 2)
      put('tailBytes', (tail[mid] + tail[tail.length - 1 - mid]) / 2)
    }
  }
  assert.ok(Object.values(metrics).every(Number.isFinite), 'Missing window counters')
  return metrics
}
