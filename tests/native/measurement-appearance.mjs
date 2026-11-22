/**
 * The window's transparency for a measurement run (GEN-228). Without
 * `SPHYRNA_MEASURE_TRANSLUCENCY` a run keeps whatever the fresh store starts
 * with (Off). With it, the run chooses the value through the real Settings page
 * before sampling and asserts that it reached the page root and the native
 * window. Two diagnostic switches separate the parts of the cost:
 * `SPHYRNA_MEASURE_BACKDROP=none` injects a page style that removes every CSS
 * backdrop-filter, and `SPHYRNA_MEASURE_WINDOW_MATERIAL=none` makes the
 * measurement host keep the window transparent without the native material.
 */
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

const LABELS = { off: 'Off', translucent: 'Translucent', liquidGlass: 'Liquid Glass' }

function requested() {
  const translucency = process.env.SPHYRNA_MEASURE_TRANSLUCENCY
  if (translucency !== undefined && !Object.hasOwn(LABELS, translucency))
    throw new Error(`SPHYRNA_MEASURE_TRANSLUCENCY must be off, translucent or liquidGlass, not '${translucency}'`)
  for (const name of ['SPHYRNA_MEASURE_BACKDROP', 'SPHYRNA_MEASURE_WINDOW_MATERIAL']) {
    const value = process.env[name]
    if (value !== undefined && value !== 'none') throw new Error(`${name} accepts only 'none', not '${value}'`)
  }
  return {
    translucency: translucency ?? null,
    backdrop: process.env.SPHYRNA_MEASURE_BACKDROP ?? null,
    windowMaterial: process.env.SPHYRNA_MEASURE_WINDOW_MATERIAL ?? null
  }
}

/** Host environment for the window; call before it opens. Validates the variables. */
export function appearanceEnvironment() {
  const { windowMaterial } = requested()
  return windowMaterial ? { SPHYRNA_MEASURE_WINDOW_MATERIAL: windowMaterial } : {}
}

async function windowOpaque(app) {
  return (await readFile(join(app.control, 'window-opaque'), 'utf8').catch(() => null)) ?? null
}

async function observed(app) {
  const page = await app.browser.execute(() => ({
    root: document.documentElement.dataset.windowMaterial ?? 'off',
    translucentSidebar: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-translucent-sidebar'),
    composerGlass: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-composer-glass'),
    backdropFilters: [...document.querySelectorAll('*')].filter((node) => {
      const value = getComputedStyle(node).backdropFilter
      return value && value !== 'none'
    }).length
  }))
  const opaque = await windowOpaque(app)
  return { ...page, windowOpaque: opaque === null ? null : opaque === 'true' }
}

/**
 * Apply the requested transparency in an open window on the composer, then
 * return the requested and observed condition for the run's record.
 */
export async function applyMeasuredAppearance(app) {
  const wanted = requested()
  const { browser } = app
  if (wanted.translucency) {
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
    const option = browser.$('[aria-label="Transparency"]').$(`button=${LABELS[wanted.translucency]}`)
    await option.waitForDisplayed()
    if ((await option.getAttribute('data-state')) !== 'on') {
      await option.click()
      await until(
        async () =>
          (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
        'appearance saved'
      )
    }
    await browser.$('button[aria-label="Close settings"]').click()
    await browser.$('button[aria-label="Close settings"]').waitForExist({ reverse: true })
    const opaque = wanted.translucency === 'off'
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
  const seen = await observed(app)
  if (wanted.translucency) {
    assert.equal(seen.root, wanted.translucency, 'the page root shows the requested transparency')
    assert.equal(seen.translucentSidebar, wanted.translucency !== 'off', 'the shell follows the transparency')
  }
  if (wanted.backdrop === 'none') assert.equal(seen.backdropFilters, 0, 'no element keeps a backdrop-filter')
  return { requested: wanted, observed: seen }
}
