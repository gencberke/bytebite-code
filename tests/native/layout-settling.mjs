/**
 * Settled layout reads for native cases.
 *
 * A layout value read on an animation frame can still be moving: a frame callback
 * runs before ResizeObserver restores the reading anchor, and a busy machine
 * delays the frames that finish loading. A fixed number of frames therefore
 * decides an outcome by timing. Instead, sample the value on every frame until
 * it has stayed unchanged for a stated number of frames and a stated time, under
 * a deadline; the caller then asserts on the settled value.
 *
 * A hidden or covered WebKit window delivers no animation frames (GEN-89), so a
 * wait that times out names what it waited for, the frames it saw, the window's
 * visibility and focus, and the last values.
 */

/**
 * Defaults: eight unchanged frames (the window the old fixed samples covered)
 * spanning at least 100 ms, within 5 s. Values within 0.5 CSS px count as
 * unchanged; WebKit lays out in quarter pixels.
 */
export const SETTLE = { frames: 8, quietMs: 100, timeoutMs: 5000, tolerance: 0.5 }

// Runs in the page as a WebDriver script body; the sampler's source is spliced in
// because a function cannot cross WebDriver as an argument.
const settleLoop = `
  const done = arguments[arguments.length - 1]
  const args = arguments[0]
  const settle = arguments[1]
  const same = (a, b) => {
    if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= settle.tolerance
    if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return a === b
    const keys = new Set([...Object.keys(a), ...Object.keys(b)])
    return [...keys].every((key) => same(a[key], b[key]))
  }
  // Consecutive equal samples collapse into one segment, so the record stays small.
  const segments = []
  const start = performance.now()
  let previous
  let runStart = 0
  let runFrames = 0
  let frames = 0
  let finished = false
  const finish = (outcome) => {
    if (finished) return
    finished = true
    clearTimeout(timer)
    done({
      ...outcome,
      value: previous,
      frames,
      runFrames,
      elapsedMs: Math.round(performance.now() - start),
      samples: segments.slice(-12),
      droppedSegments: Math.max(0, segments.length - 12),
      visibility: document.visibilityState,
      focused: document.hasFocus()
    })
  }
  const timer = setTimeout(() => finish({ settled: false }), settle.timeoutMs)
  const frame = () => {
    if (finished) return
    let value
    try {
      value = sample(...args)
    } catch (error) {
      return finish({ settled: false, sampleError: String(error) })
    }
    frames++
    const now = performance.now()
    if (frames > 1 && same(value, previous)) {
      runFrames++
      segments.at(-1).frames++
    } else {
      runFrames = 1
      runStart = now
      segments.push({ value, frames: 1 })
    }
    previous = value
    if (runFrames >= settle.frames && now - runStart >= settle.quietMs) finish({ settled: true })
    else requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
`

/**
 * Sample `sample(...args)` in the page on each animation frame until it settles.
 * `sample` must be a self-contained function returning JSON data; it is
 * serialized into the page. Returns the settled value with the samples seen on
 * the way, or throws a timeout that describes the wait.
 */
export async function settledSample(browser, description, sample, args = [], options = {}) {
  const settle = { ...SETTLE, ...options }
  const outcome = await browser.executeAsync(`const sample = (${sample});\n${settleLoop}`, args, settle)
  if (outcome.settled) return outcome
  const bound = `unchanged for ${settle.frames} frames and ${settle.quietMs} ms, within ${settle.timeoutMs} ms`
  const frames = outcome.frames
    ? `${outcome.frames} frames seen`
    : 'no animation frames delivered (a hidden or covered window delivers none)'
  const window = `window ${outcome.visibility}, ${outcome.focused ? 'focused' : 'not focused'}`
  const detail = outcome.sampleError ? `sample failed: ${outcome.sampleError}` : `${frames}; ${window}`
  throw new Error(
    `Timed out: ${description} did not settle (${bound}); ${detail}; last values ${JSON.stringify(outcome.samples)}`
  )
}
