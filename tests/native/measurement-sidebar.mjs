import assert from 'node:assert/strict'
import { setTimeout as sleep } from 'node:timers/promises'
import { revealSessions, until } from './codex-app.mjs'
import { applyMeasuredAppearance, appearanceEnvironment } from './measurement-appearance.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { macCounters } from './measurement-macos.mjs'
import { focusAtLaunch, power, sampleWindow, watchFocus, windowMetrics } from './measurement-window-phases.mjs'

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

export function sidebarMetrics(phases) {
  const metrics = windowMetrics(phases)
  for (const { name, info } of phases) {
    if (info) {
      assert.ok(info.range > 0 && Math.abs(info.bottom - info.range) <= 1 && info.end === 0, 'Incomplete scroll')
      assert.equal(info.frames.length, 240)
      metrics[name + '.frameP95Ms'] = [...info.frames].sort((a, b) => a - b)[227]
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

export async function sidebar({ service, binary, root, fixtures, index }, { scrollOnly = false } = {}) {
  const store = await fixtures.store('sessions10x')
  const workspace = await fixtures.workspace()
  const app = new MeasuredApp({
    service,
    binary,
    root,
    id: (scrollOnly ? 'sidebar-scroll-' : 'sidebar-') + index,
    workspace
  })
  Object.assign(app.environment, appearanceEnvironment())
  await app.useStore(store.directory)
  await app.allowResume(store.spec.sessions)
  const sample = await macCounters(root)
  focusAtLaunch(app, root, binary)
  return app.measure(async () => {
    const browser = app.browser
    const ids = app.firstLook
    const appearance = await applyMeasuredAppearance(app, {
      translucency: scrollOnly ? 'max' : 'medium',
      motion: 'full',
      mode: 'dark',
      windowSize: '1280x850'
    })
    const stress = appearance.requested.translucency === 'max'
    assert.ok(stress || (!scrollOnly && appearance.requested.translucency === 'medium'))
    const phases = []
    const powerSource = power()
    assert.ok(powerSource)
    await watchFocus(browser)
    await browser.execute(() => {
      // Count delivered layout size changes without forcing a synchronous layout.
      window.__sidebarLayout = 0
      const row = document.querySelector('[data-session-row-id]')
      const observer = new ResizeObserver(() => window.__sidebarLayout++)
      if (row) for (let p = row.parentElement; p && p !== document.body; p = p.parentElement) observer.observe(p)
      window.__sidebarObserver = observer
    })
    const snapshot = () =>
      browser.execute(() => ({
        rows: document.querySelectorAll('[data-session-row-id]').length,
        resizeDeliveries: window.__sidebarLayout,
        nodes: document.querySelectorAll('*').length,
        focused: document.hasFocus() && !document.hidden && !window.__measureFocusLost,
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
      const measured = await sampleWindow(sample, ids, name, ms, body)
      const state = await snapshot()
      assert.ok(state.focused, 'Sidebar lost focus during ' + name)
      assert.equal(state.width, appearance.observed.windowRect.width)
      assert.equal(state.height, appearance.observed.windowRect.height)
      assert.equal(state.rows, store.spec.sessions)
      assert.equal(state.activity, activity)
      assert.equal(power(), powerSource)
      phases.push({ ...measured, state })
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
      if (scrollOnly) await phase('rest' + n, 9000, async () => {}, true)
      else if (stress)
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
