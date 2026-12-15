/**
 * Pre-M2 long-Session scroll-back (GEN-245): open the 2,000-item Session at its end, scroll up
 * to its first Turn the way a reader drags back through history, then return to the end. Frame
 * times, older-page reads, resident history and WebContent memory are kept, so retention and
 * paging can be judged on a Session far longer than a day's work.
 */
import { until } from './codex-app.mjs'
import { MeasuredApp, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { measureRendererPhase } from './measurement-renderer-phase.mjs'
import { startFrames, stopFrames } from './measurement-page.mjs'

/** Pixels per animation frame: a brisk drag, well past the history page threshold. */
export const SCROLL_STEP_PX = 600
/** The walk gives up here and records that it never reached the edge. */
const WALK_LIMIT_MS = 90000
/** The edge counts as reached once nothing older is loading for this long. */
const SETTLE_MS = 1500

/**
 * Scrolls the transcript one step per frame until the requested edge holds still. It runs in the
 * page and leaves its result on `window.__scrollBackWalk`: a WebDriver request is bounded far
 * below the walk, so the runner polls instead of waiting on one script.
 */
function walk(direction, step, limitMs, settleMs) {
  window.__scrollBackWalk = undefined
  const done = (result) => (window.__scrollBackWalk = result)
  const scroller = document.querySelector('[data-slot="history-scroll"]')
  const startedAt = performance.now()
  let stillSince = null
  const tick = () => {
    const now = performance.now()
    const atEdge =
      direction === 'up'
        ? scroller.scrollTop <= 1 && !document.querySelector('[data-slot="history-edge"]')
        : scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop <= 1
    if (atEdge) stillSince ??= now
    else stillSince = null
    if (stillSince !== null && now - stillSince >= settleMs) return done({ reached: true, ms: stillSince - startedAt })
    if (now - startedAt > limitMs) return done({ reached: false, ms: now - startedAt })
    scroller.scrollBy(0, direction === 'up' ? -step : step)
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
}

export async function scrollBack({ service, binary, root, fixtures, index }) {
  const store = await fixtures.store('stream2000')
  const workspace = await fixtures.workspace()
  const app = new MeasuredApp({ service, binary, root, id: `scroll-back-${index}`, workspace })
  await app.useStore(store.directory)
  const sampler = process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY ? await macCounters(workspace) : undefined
  let appearance
  let measured
  let frames
  const legs = {}
  await app.measure(async () => {
    if (sampler) appearance = await applyMeasuredAppearance(app)
    await app.browser.$('[data-session-row-id] [role="button"]').click()
    await until(async () => (await app.browser.$$('[data-turn-status]')).length > 0, 'the 2,000-item Session shows')
    measured = await measureRendererPhase(app, sampler, async () => {
      await startFrames(app.browser)
      for (const direction of ['up', 'down']) {
        const readsBefore = (await app.browser.execute(() => window.__measure.reads.length)) ?? 0
        await app.browser.execute(walk, direction, SCROLL_STEP_PX, WALK_LIMIT_MS, SETTLE_MS)
        const result = await until(
          () => app.browser.execute(() => window.__scrollBackWalk),
          `the ${direction} walk settles`,
          WALK_LIMIT_MS + 15000
        )
        const reads = await app.browser.execute((from) => window.__measure.reads.slice(from), readsBefore)
        legs[direction] = {
          ...result,
          reads: reads.length,
          readBytes: reads.reduce((sum, read) => sum + read.bytes, 0)
        }
      }
      frames = await stopFrames(app.browser)
    })
  })
  const metrics = {}
  const set = (name, value) => {
    if (Number.isFinite(value)) metrics[`scrollBack.${name}`] = value
  }
  set('historyItems', store.summary.items)
  for (const [direction, leg] of Object.entries(legs)) {
    set(`${direction}.reached`, leg.reached ? 1 : 0)
    set(`${direction}.ms`, leg.ms)
    set(`${direction}.reads`, leg.reads)
    set(`${direction}.readBytes`, leg.readBytes)
  }
  set('longestFrameMs', frames.longestFrameMs)
  set('medianFrameMs', frames.medianFrameMs)
  set('framesOver33Ms', frames.framesOver33Ms)
  set('framesOver50Ms', frames.framesOver50Ms)
  set('frames', frames.frames)
  set('maxDrawnRows', frames.maxDrawnRows)
  set('maxResidentEntries', frames.maxResidentEntries)
  set('maxResidentBytes', frames.maxResidentBytes)
  for (const [name, value] of Object.entries(measured)) set(name, value)
  Object.assign(metrics, lockMetrics(app.aggregates))
  return {
    metrics,
    raw: {
      appearance,
      legs,
      frames: { ...frames, deltas: undefined },
      resources: app.result.resources,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
