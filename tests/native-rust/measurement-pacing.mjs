// Input on a fixed schedule from inside the beta's page, the counterpart of
// the native driver's `repeat` step. A WebDriver command per input would run
// in the measured processes and count as work of the beta.
import assert from 'node:assert/strict'
import { setTimeout as sleep } from 'node:timers/promises'

// Serialized into the page.
function pace({ kind, count, everyMs, delta }) {
  const run = { seen: [], latency_ms: Array(count).fill(null), error: null }
  // Kept per series: the next one starts before anyone reads this one.
  ;(window.__paced ??= []).push(run)
  const began = performance.now()
  const sidebar = (label) => document.querySelector('button[aria-label="' + label + '"]')
  const editor = () => document.querySelector('textarea[aria-label="Message"]')
  const actions = {
    toggle_sidebar(turn) {
      sidebar(turn % 2 ? 'Show sidebar' : 'Hide sidebar').click()
    },
    type(turn) {
      const input = editor()
      if (document.activeElement !== input) throw Error('composer is not focused')
      const key = turn % 6 === 5 ? ' ' : 'e'
      const length = input.value.length + 1
      const sent = performance.now()
      const event = { key, bubbles: true, cancelable: true }
      input.dispatchEvent(new KeyboardEvent('keydown', event))
      document.execCommand('insertText', false, key)
      input.dispatchEvent(new KeyboardEvent('keyup', event))
      // The first callback runs before the frame that draws the character,
      // the second one after it.
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (editor()?.value.length >= length) run.latency_ms[turn] = performance.now() - sent
        })
      )
    },
    scroll() {
      const pane = document.querySelector('[data-slot="history-scroll"]')
      // WebKit's synthetic wheel delivers reader intent but has no native scroll default.
      pane.dispatchEvent(new WheelEvent('wheel', { deltaY: delta, bubbles: true }))
      pane.scrollBy(0, delta)
    }
  }
  const outcomes = {
    toggle_sidebar: () => sidebar('Hide sidebar') !== null,
    type: () => editor()?.value.length,
    // The first visible Turn. Offsets shift when older Turns load or unload.
    scroll: () => {
      const pane = document.querySelector('[data-slot="history-scroll"]')
      const { top } = pane.getBoundingClientRect()
      const turns = [...pane.querySelectorAll('[data-turn-id][data-turn-status]')]
      return turns.find((turn) => turn.getBoundingClientRect().bottom > top)?.dataset.turnId ?? null
    }
  }
  const step = (turn) => {
    try {
      actions[kind](turn)
    } catch (error) {
      run.error = String(error)
      return
    }
    // Absolute times: one late wake must not stretch the series.
    setTimeout(
      () => {
        try {
          run.seen.push(outcomes[kind]())
        } catch (error) {
          run.error = String(error)
          return
        }
        if (turn + 1 < count) step(turn + 1)
      },
      Math.max(0, began + (turn + 1) * everyMs - performance.now())
    )
  }
  step(0)
}

/** Start the series and wait for its length without touching the page. */
export async function startPaced(browser, series) {
  const from = performance.now()
  await browser.execute(pace, series)
  await sleep(series.count * series.everyMs - (performance.now() - from))
}

/** Read the outcomes of the last series, in order. Call it after the closing
 * mark of a scored phase. */
export async function pacedOutcomes(browser, ...series) {
  const deadline = Date.now() + 5000
  for (;;) {
    const runs = await browser.execute((n) => (window.__paced ?? []).slice(-n), series.length)
    assert.equal(runs.length, series.length, 'missing paced input')
    for (const { error } of runs) assert.ok(!error, error)
    if (runs.every((run, i) => run.seen.length === series[i].count)) return runs
    assert.ok(Date.now() < deadline, 'paced input fell behind')
    await sleep(50)
  }
}

/** Count scene frames in the beta. One frame may take several draw calls. */
export async function countSceneFrames(browser) {
  await browser.execute(() => {
    if (window.__sceneFrames !== undefined) return
    window.__sceneFrames = 0
    const target = WebGL2RenderingContext.prototype
    const { drawArrays } = target
    let last
    target.drawArrays = function (...args) {
      const now = document.timeline.currentTime
      if (now !== last) {
        last = now
        window.__sceneFrames++
      }
      return drawArrays.apply(this, args)
    }
  })
}
