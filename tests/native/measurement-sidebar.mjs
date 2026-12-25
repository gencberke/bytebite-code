import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout as sleep } from 'node:timers/promises'
import { revealSessions, until } from './codex-app.mjs'
import { applyMeasuredAppearance, appearanceEnvironment } from './measurement-appearance.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { macCounters } from './measurement-macos.mjs'
import { pageWindow, hostWindow } from './window-visibility.mjs'

const roles = ['host', 'webContent', 'webkitGpu', 'network']
const sum = (sample, key) => roles.reduce((total, role) => total + sample[role][key], 0)
const power = () => execFileSync('/usr/bin/pmset', ['-g', 'batt'], { encoding: 'utf8' }).split("'")[1]

async function focusSidebar(app, root, host, binary) {
  if ((await pageWindow(app.browser)).focused) return
  await hostWindow(app.control, 'restore')
  if ((await pageWindow(app.browser)).focused) return
  const bundle = join(root, 'MeasureFocus.app')
  const contents = join(bundle, 'Contents')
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
    fileURLToPath(new URL('./measurement-focus.m', import.meta.url)),
    '-o',
    join(contents, 'MacOS', 'MeasureFocus')
  ])
  execFileSync('/usr/bin/open', ['-n', '-W', bundle, '--args', String(host), binary], { timeout: 10000 })
  await until(async () => (await pageWindow(app.browser)).focused, 'focused measurement window', 5000)
}

function scroll(browser) {
  return browser.executeAsync((done) => {
    let el = document.querySelector('[data-session-row-id]')
    while (el && !['auto', 'scroll'].includes(getComputedStyle(el).overflowY)) el = el.parentElement
    if (!el) return done({ error: 'No Session scroller' })
    const range = el.scrollHeight - el.clientHeight
    const frames = []
    let i = 0,
      last,
      bottom = 0
    function step(t) {
      if (i) frames.push(t - last)
      last = t
      el.scrollTop = Math.round((range * (1 - Math.cos((i * Math.PI) / 60))) / 2)
      if (i === 60) bottom = el.scrollTop
      if (++i <= 240) requestAnimationFrame(step)
      else done({ range, bottom, end: el.scrollTop, frames })
    }
    requestAnimationFrame(step)
  })
}

// A phase includes a fixed observation window. Only the active scroll interval
// contributes to scroll CPU, so fast runs do not benefit from longer idle tails.
export function sidebarMetrics(phases) {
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
    if (info) {
      assert.ok(info.range > 0 && Math.abs(info.bottom - info.range) <= 1 && info.end === 0, 'Incomplete scroll')
      assert.equal(info.frames.length, 240)
      put('frameP95Ms', [...info.frames].sort((a, b) => a - b)[227])
    }
    if (name === 'recovery') {
      const tail = samples
        .filter((s) => end - s.at <= 5000)
        .map((s) => sum(s, 'footprintBytes'))
        .sort((a, b) => a - b)
      const mid = Math.floor(tail.length / 2)
      put('tailBytes', (tail[mid] + tail[tail.length - 1 - mid]) / 2)
    }
  }
  for (const phase of ['scroll', 'toggle']) {
    if (phase + '3.peakBytes' in metrics) {
      metrics[phase + '.growthBytes'] = metrics[phase + '3.peakBytes'] - metrics[phase + '1.peakBytes']
    }
  }
  assert.ok(Object.values(metrics).every(Number.isFinite), 'Missing sidebar counters')
  return metrics
}

export async function sidebar({ service, binary, root, fixtures, index }) {
  const store = await fixtures.store('sessions10x')
  const workspace = await fixtures.workspace()
  const app = new MeasuredApp({ service, binary, root, id: 'sidebar-' + index, workspace })
  Object.assign(app.environment, appearanceEnvironment())
  await app.useStore(store.directory)
  await app.allowResume(store.spec.sessions)
  const sample = await macCounters(root)
  return app.measure(async () => {
    const browser = app.browser
    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid)
    await focusSidebar(app, root, ids.host, binary)
    const appearance = await applyMeasuredAppearance(app, {
      translucency: 'medium',
      motion: 'full',
      mode: 'dark',
      windowSize: '1280x850'
    })
    const stress = appearance.requested.translucency === 'max'
    assert.ok(stress || appearance.requested.translucency === 'medium')
    const phases = []
    const powerSource = power()
    assert.ok(powerSource)
    await browser.execute(() => {
      window.__sidebarFocusLost = false
      // Count delivered layout size changes without forcing a synchronous layout.
      window.__sidebarLayout = 0
      const row = document.querySelector('[data-session-row-id]')
      const observer = new ResizeObserver(() => window.__sidebarLayout++)
      if (row) for (let p = row.parentElement; p && p !== document.body; p = p.parentElement) observer.observe(p)
      window.__sidebarObserver = observer
      const lost = () => {
        window.__sidebarFocusLost = true
      }
      window.addEventListener('blur', lost)
      document.addEventListener('visibilitychange', lost)
    })
    const snapshot = () =>
      browser.execute(() => ({
        rows: document.querySelectorAll('[data-session-row-id]').length,
        resizeDeliveries: window.__sidebarLayout,
        nodes: document.querySelectorAll('*').length,
        focused: document.hasFocus() && !document.hidden && !window.__sidebarFocusLost,
        width: innerWidth,
        height: innerHeight,
        dpr: devicePixelRatio,
        activity: document.querySelector('button[aria-label="Activity view"]')?.getAttribute('aria-pressed') === 'true'
      }))
    const click = async (label) => {
      const button = await browser.$('button[aria-label="' + label + '"]')
      await button.waitForDisplayed({ timeout: 5000 })
      await button.click()
    }
    const phase = async (name, ms, body, activity) => {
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
      const state = await snapshot()
      assert.ok(state.focused, 'Sidebar lost focus during ' + name)
      assert.equal(state.width, appearance.observed.windowRect.width)
      assert.equal(state.height, appearance.observed.windowRect.height)
      assert.equal(state.rows, store.spec.sessions)
      assert.equal(state.activity, activity)
      assert.equal(power(), powerSource)
      phases.push({ name, start, activeEnd, end, state, samples, info })
    }
    await sleep(stress ? 9000 : 14000)
    if (!stress) {
      await phase(
        'expand',
        5000,
        async () => {
          await revealSessions(browser)
        },
        false
      )
      await phase('projects', 6500, () => scroll(browser), false)
    }
    await phase(
      'activity',
      stress ? 6500 : 7500,
      async () => {
        await click('Activity view')
        await until(async () => (await snapshot()).activity, 'Activity selected')
      },
      true
    )
    for (let n = 1; n <= (stress ? 3 : 1); n++) {
      await phase('scroll' + n, stress ? 5500 : 6500, () => scroll(browser), true)
      if (stress)
        await phase(
          'toggle' + n,
          9000,
          async () => {
            for (let i = 0; i < 6; i++) {
              await click('Hide sidebar')
              await click('Show sidebar')
            }
          },
          true
        )
    }
    if (stress) await phase('recovery', 30500, async () => {}, true)
    return { metrics: sidebarMetrics(phases), raw: { appearance, powerSource, ids, phases } }
  })
}
