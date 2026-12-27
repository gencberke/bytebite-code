/**
 * The window's transparency for a measurement run (GEN-228). Without
 * `BYTEBITE_CODE_MEASURE_TRANSLUCENCY` a run keeps whatever the fresh store starts
 * with (Off). With it, the run chooses the value through the real Settings page
 * before sampling and asserts that it reached the page root and the native
 * window. Two diagnostic switches separate the parts of the cost:
 * `BYTEBITE_CODE_MEASURE_BACKDROP=none` injects a page style that removes every CSS
 * backdrop-filter, and `BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL=none` makes the
 * measurement host keep the window transparent without the native material.
 * `BYTEBITE_CODE_MEASURE_WINDOW_SHADOW=none` makes the measurement host turn off the
 * window's shadow, and `BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND=clear` makes it back a
 * transparent window with clear instead of the product's 1% fill of its color.
 * `BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE=true` makes it mark the window opaque while it keeps
 * its material, which separates the window's opacity flag from what it draws.
 * `BYTEBITE_CODE_MEASURE_MODE=light|dark` chooses the app's Theme through the same
 * Settings page, so a run can compare the window in both. `BYTEBITE_CODE_MEASURE_SCENE`
 * (D-98) turns the scene off everywhere (`none`), or shows Orbit beside conversations
 * too, moving (`sessions`) or at rest (`sessions-still`). `BYTEBITE_CODE_MEASURE_PAGE`
 * and `BYTEBITE_CODE_MEASURE_WINDOW_SIZE` change the page or the window's size and
 * place afterwards.
 */
import { chooseScene, chooseSetting } from './steps/settings-steps.mjs'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

const LABELS = { off: 'Off', min: '10%', low: '20%', mediumLow: '30%', medium: '40%', high: '60%', max: '80%' }
const MODES = { light: 'Light', dark: 'Dark' }
const SCENES = ['none', 'sessions', 'sessions-still']
const MOTIONS = { full: 'Full', reduced: 'Reduced', system: 'System' }

/**
 * Diagnostic page states for `BYTEBITE_CODE_MEASURE_PAGE` (GEN-228), applied after the
 * transparency: `blank` hides every element over a transparent root, `still`
 * stops CSS animations, transitions and the caret and blurs the focused
 * element, `flat` removes `will-change` and transforms that promote layers.
 * `opaque` paints the page root opaque, `content-opaque` paints only the
 * conversation panel opaque, `nomask` removes every mask-image, and `reduced`
 * sets the root's data-motion to reduced as Settings' Motion would. `nobreathe`
 * stops the working bar's breathing text and `nospin` the spinners, and `stepped`
 * moves the spinners in 8 steps and the breathing text in 4 per cycle.
 * `nospin-still` stops the spinners, transitions and the caret but keeps the
 * breathing text. None is a product state.
 */
const PAGE_PROBES = {
  blank: 'html, body { background: transparent !important; } body > * { display: none !important; }',
  still:
    '*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }',
  flat: '*, *::before, *::after { will-change: auto !important; transform: none !important; }',
  opaque: 'html, body { background-color: var(--background) !important; }',
  'content-opaque': '.surface-frame[data-translucent] { background-color: var(--panel) !important; }',
  nomask: '*, *::before, *::after { mask-image: none !important; -webkit-mask-image: none !important; }',
  reduced: '',
  nobreathe: '.text-breathe { animation: none !important; }',
  nospin: '[data-slot="spinner"] { animation: none !important; }',
  stepped:
    '[data-slot="spinner"] { animation-timing-function: steps(8, end) !important; } .text-breathe { animation-timing-function: steps(4, end) !important; }',
  'nospin-still':
    '*, *::before, *::after { transition: none !important; caret-color: transparent !important; } [data-slot="spinner"] { animation: none !important; }'
}

function requested() {
  const translucency = process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY
  if (process.platform === 'win32' && (translucency === 'min' || translucency === 'mediumLow'))
    throw new Error('Windows offers only off, low, medium, high or max for BYTEBITE_CODE_MEASURE_TRANSLUCENCY')
  if (translucency !== undefined && !Object.hasOwn(LABELS, translucency))
    throw new Error(
      `BYTEBITE_CODE_MEASURE_TRANSLUCENCY must be off, min, low, mediumLow, medium, high or max, not '${translucency}'`
    )
  for (const name of [
    'BYTEBITE_CODE_MEASURE_BACKDROP',
    'BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL',
    'BYTEBITE_CODE_MEASURE_WINDOW_SHADOW'
  ]) {
    const value = process.env[name]
    if (value !== undefined && value !== 'none') throw new Error(`${name} accepts only 'none', not '${value}'`)
  }
  const windowOpaque = process.env.BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE
  if (windowOpaque !== undefined && windowOpaque !== 'true')
    throw new Error(`BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE accepts only 'true', not '${windowOpaque}'`)
  const background = process.env.BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND
  if (background !== undefined && background !== 'clear')
    throw new Error(`BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND accepts only 'clear', not '${background}'`)
  const mode = process.env.BYTEBITE_CODE_MEASURE_MODE
  if (mode !== undefined && !Object.hasOwn(MODES, mode))
    throw new Error(`BYTEBITE_CODE_MEASURE_MODE must be light or dark, not '${mode}'`)
  const motion = process.env.BYTEBITE_CODE_MEASURE_MOTION
  if (motion !== undefined && !Object.hasOwn(MOTIONS, motion))
    throw new Error(`BYTEBITE_CODE_MEASURE_MOTION must be full, reduced or system, not '${motion}'`)
  const scene = process.env.BYTEBITE_CODE_MEASURE_SCENE
  if (scene !== undefined && !SCENES.includes(scene))
    throw new Error(`BYTEBITE_CODE_MEASURE_SCENE must be one of ${SCENES.join(', ')}, not '${scene}'`)
  const page = process.env.BYTEBITE_CODE_MEASURE_PAGE
  if (page !== undefined && !Object.hasOwn(PAGE_PROBES, page))
    throw new Error(`BYTEBITE_CODE_MEASURE_PAGE must be one of ${Object.keys(PAGE_PROBES).join(', ')}, not '${page}'`)
  const size = process.env.BYTEBITE_CODE_MEASURE_WINDOW_SIZE
  if (size !== undefined && !/^\d+x\d+(@\d+,\d+)?$/.test(size))
    throw new Error(`BYTEBITE_CODE_MEASURE_WINDOW_SIZE must be <width>x<height>[@<x>,<y>], not '${size}'`)
  return {
    translucency: translucency ?? null,
    mode: mode ?? null,
    motion: motion ?? null,
    scene: scene ?? null,
    windowSize: size ?? null,
    backdrop: process.env.BYTEBITE_CODE_MEASURE_BACKDROP ?? null,
    windowMaterial: process.env.BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL ?? null,
    windowShadow: process.env.BYTEBITE_CODE_MEASURE_WINDOW_SHADOW ?? null,
    windowBackground: background ?? null,
    windowOpaque: windowOpaque ?? null,
    page: page ?? null
  }
}

/** Host environment for the window; call before it opens. Validates the variables. */
export function appearanceEnvironment() {
  const { windowMaterial, windowShadow, windowBackground, windowOpaque } = requested()
  return {
    ...(windowOpaque ? { BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE: windowOpaque } : {}),
    ...(windowMaterial ? { BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL: windowMaterial } : {}),
    ...(windowShadow ? { BYTEBITE_CODE_MEASURE_WINDOW_SHADOW: windowShadow } : {}),
    ...(windowBackground ? { BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND: windowBackground } : {})
  }
}

async function windowOpaque(app) {
  return (await readFile(join(app.control, 'window-opaque'), 'utf8').catch(() => null)) ?? null
}

async function observed(app) {
  const page = await app.browser.execute(() => ({
    root: document.documentElement.dataset.windowMaterial ?? 'off',
    motion: document.documentElement.dataset.motion ?? null,
    dark: document.documentElement.classList.contains('dark'),
    translucentSidebar: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-translucent-sidebar'),
    composerGlass: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-composer-glass'),
    backdropFilters: [...document.querySelectorAll('*')].filter((node) => {
      const value = getComputedStyle(node).backdropFilter
      return value && value !== 'none'
    }).length
  }))
  const opaque = await windowOpaque(app)
  const shadow = await readFile(join(app.control, 'window-shadow'), 'utf8').catch(() => null)
  return {
    ...page,
    windowOpaque: opaque === null ? null : opaque === 'true',
    windowShadow: shadow === null ? null : shadow === 'true'
  }
}

/**
 * What the page does by itself for two seconds at rest: animation frames, timer
 * callbacks and DOM mutations, plus the running animations. The wrappers are
 * removed afterwards, so the sampling phase that follows runs without them.
 */
async function restActivity(browser) {
  return browser.executeAsync((done) => {
    const counts = { frames: 0, timeouts: 0, intervals: 0, mutations: 0 }
    const original = { raf: window.requestAnimationFrame, timeout: window.setTimeout, interval: window.setInterval }
    window.requestAnimationFrame = (callback) => original.raf.call(window, (time) => (counts.frames++, callback(time)))
    window.setTimeout = (callback, ...rest) =>
      original.timeout.call(
        window,
        typeof callback === 'function' ? (...a) => (counts.timeouts++, callback(...a)) : callback,
        ...rest
      )
    window.setInterval = (callback, ...rest) =>
      original.interval.call(
        window,
        typeof callback === 'function' ? (...a) => (counts.intervals++, callback(...a)) : callback,
        ...rest
      )
    const observer = new MutationObserver((records) => (counts.mutations += records.length))
    observer.observe(document.documentElement, {
      subtree: true,
      childList: true,
      attributes: true,
      characterData: true
    })
    original.timeout.call(
      window,
      () => {
        observer.disconnect()
        Object.assign(window, {
          requestAnimationFrame: original.raf,
          setTimeout: original.timeout,
          setInterval: original.interval
        })
        const animations = document
          .getAnimations()
          .filter((animation) => animation.playState === 'running')
          .map((animation) => ({
            name: animation.animationName ?? animation.transitionProperty ?? animation.constructor.name,
            target: animation.effect?.target?.getAttribute?.('data-slot') ?? animation.effect?.target?.tagName
          }))
        done({ ...counts, seconds: 2, runningAnimations: animations, focused: document.activeElement?.tagName ?? null })
      },
      2000
    )
  })
}

/**
 * Apply the requested transparency in an open window on the composer, then
 * return the requested and observed condition for the run's record.
 */
export async function applyMeasuredAppearance(app, defaults = {}) {
  const wanted = requested()
  for (const [key, value] of Object.entries(defaults)) wanted[key] ??= value
  const { browser } = app
  const choose = async (group, label) => {
    await chooseSetting(browser, group, label)
    await until(
      async () => (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
      `${group} ${label} saved`
    )
  }
  if (wanted.translucency || wanted.mode || wanted.motion || wanted.scene) {
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
    if (wanted.mode) await choose('Theme', MODES[wanted.mode])
    if (wanted.motion) await choose('Motion', MOTIONS[wanted.motion])
    if (wanted.translucency) await choose('Transparency', LABELS[wanted.translucency])
    if (wanted.scene) await browser.$('aside[aria-label="Settings pages"]').$('button=Scene').click()
    if (wanted.scene === 'none') {
      await chooseScene(browser, 'None')
      await until(
        async () =>
          (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
        'no scene saved'
      )
    } else if (wanted.scene) {
      await chooseScene(browser, 'Orbit')
      await choose('Scene movement', wanted.scene === 'sessions' ? 'Normal' : 'Still')
      const shown = browser.$('button[aria-label="Show in sessions"]')
      if ((await shown.getAttribute('aria-checked')) !== 'true') await shown.click()
      await until(
        async () =>
          (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
        'Show in sessions saved'
      )
    }
    await browser.$('button[aria-label="Close settings"]').click()
    await browser.$('button[aria-label="Close settings"]').waitForExist({ reverse: true })
  }
  if (wanted.translucency) {
    const opaque = wanted.translucency === 'off' || wanted.windowOpaque === 'true'
    await until(
      async () => (await windowOpaque(app)) === String(opaque),
      `native window opacity is ${opaque} for ${wanted.translucency}`
    )
  }
  if (wanted.backdrop === 'none') {
    await browser.execute(() => {
      const style = document.createElement('style')
      style.dataset.measureAblation = 'backdrop'
      style.textContent =
        '*, *::before, *::after { backdrop-filter: none !important; -webkit-backdrop-filter: none !important; }'
      document.head.append(style)
    })
  }
  if (wanted.windowSize) {
    const [width, height, x, y] = wanted.windowSize.split(/[x@,]/).map(Number)
    if (x === undefined) await browser.setWindowSize(width, height)
    else await browser.setWindowRect(x, y, width, height)
  }
  if (wanted.page) {
    await browser.execute(
      (probe, css) => {
        if (probe === 'still') document.activeElement?.blur?.()
        if (probe === 'reduced') document.documentElement.dataset.motion = 'reduced'
        const style = document.createElement('style')
        style.dataset.measureAblation = `page-${probe}`
        style.textContent = css
        document.head.append(style)
      },
      wanted.page,
      PAGE_PROBES[wanted.page]
    )
  }
  const seen = {
    ...(await observed(app)),
    windowRect: await browser.getWindowRect(),
    rest: await restActivity(browser)
  }
  if (wanted.translucency) {
    assert.equal(seen.root, wanted.translucency, 'the page root shows the requested transparency')
    assert.equal(seen.translucentSidebar, wanted.translucency !== 'off', 'the shell follows the transparency')
  }
  if (wanted.motion) {
    assert.equal(
      seen.motion,
      wanted.motion === 'system' ? null : wanted.motion,
      'the page root shows the requested motion setting'
    )
  }
  if (wanted.mode) assert.equal(seen.dark, wanted.mode === 'dark', 'the page root shows the requested mode')
  if (wanted.backdrop === 'none') assert.equal(seen.backdropFilters, 0, 'no element keeps a backdrop-filter')
  if (wanted.windowShadow === 'none') assert.equal(seen.windowShadow, false, 'the native window has no shadow')
  return { requested: wanted, observed: seen }
}
