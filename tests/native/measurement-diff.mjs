import assert from 'node:assert/strict'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { prepareLargeDiff } from './file-diff.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { MeasuredApp, lockMetrics, rssReturn, slowestLockSites } from './measurement-app.mjs'

const OPENINGS = 3
const SCROLL_STOPS = 16
const SETTLE_AFTER_MS = 10000
const ROWS = 10003

function diffShows(text) {
  const shadow = document.querySelector('[data-slot="file-change-card"] diffs-container')?.shadowRoot
  return [...(shadow?.querySelectorAll('[data-line]') ?? [])].some((line) => line.textContent.trimEnd() === text)
}

function scrollDiff(browser) {
  return browser.executeAsync((stops, done) => {
    const view = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
    const scroller = view?.firstElementChild
    const shadow = view?.querySelector('diffs-container')?.shadowRoot
    if (!scroller || !shadow || scroller.scrollHeight <= scroller.clientHeight) return done(null)

    const deltas = []
    let previous
    let frame = 0
    let maxMounted = 0
    const distance = scroller.scrollHeight - scroller.clientHeight
    function step(now) {
      if (previous !== undefined) deltas.push(now - previous)
      previous = now
      maxMounted = Math.max(maxMounted, shadow.querySelectorAll('[data-line]').length)
      // Leave a frame for the virtualizer to respond to each of the evenly spaced scroll positions.
      if (frame >= stops * 2) return done({ deltas, maxMounted })
      if (frame % 2 === 0) scroller.scrollTop = (distance * (frame / 2 + 1)) / stops
      frame++
      requestAnimationFrame(step)
    }
    requestAnimationFrame(step)
  }, SCROLL_STOPS)
}

const rss = (sample, role) => sample.processes.find((process) => process.role === role).rssBytes

export async function largeDiff({ service, binary, root, fixtures, index }) {
  const workspace = await fixtures.workspace()
  const app = new MeasuredApp({ service, binary, root, id: `large-diff-${index}`, scenario: 'diff-large', workspace })
  const openings = []
  let appearance
  const counters = process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY ? await macCounters(workspace) : undefined
  let before
  let resources
  let after
  await app.measure(async () => {
    if (counters) appearance = await applyMeasuredAppearance(app)
    const card = await prepareLargeDiff(app)
    const diff = card.$('[data-slot="diff-lines"]')
    const toggle = card.$('button[aria-expanded]')
    assert.equal(await diff.isExisting(), false, 'the diff starts folded')
    await withHistoryResources(app, () => sleep(5000))
    const first = app.result.resources.samples.at(-1)
    before = Object.fromEntries(['host', 'webContent'].map((role) => [role, rss(first, role)]))

    await withHistoryResources(
      app,
      async () => {
        for (let index = 0; index < OPENINGS; index++) {
          const started = Date.now()
          await toggle.click()
          await until(() => app.browser.execute(diffShows, 'old 1'), 'first diff row')
          const shown = Date.now()
          const scroll = await scrollDiff(app.browser)
          assert.ok(scroll && scroll.maxMounted < 500, 'diff scroll reached bounded mounted rows')
          await until(() => app.browser.execute(diffShows, 'new 10000'), 'last diff row')
          await toggle.click()
          await until(async () => !(await diff.isExisting()), 'the diff closes')
          openings.push({ openToShownMs: shown - started, ...scroll })
        }
      },
      counters
    )
    resources = app.result.resources
    after = await rssReturn(app, before, { windowMs: SETTLE_AFTER_MS })
  })
  return {
    metrics: {
      'diff.coldOpenToShownMs': openings[0].openToShownMs,
      'diff.reopenToShownMs': Math.max(...openings.slice(1).map((opening) => opening.openToShownMs)),
      'diff.longestScrollFrameMs': Math.max(...openings.flatMap((opening) => opening.deltas)),
      'diff.maxMountedRows': Math.max(...openings.map((opening) => opening.maxMounted)),
      'diff.webContentBeforeBytes': before.webContent,
      'diff.webContentPeakBytes': resources.peakRssBytes.webContent,
      'diff.webContentAfterBytes': after.webContent.last,
      ...lockMetrics(app.aggregates)
    },
    raw: {
      appearance,
      rows: ROWS,
      openings,
      resources,
      rssAfterClose: after,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
