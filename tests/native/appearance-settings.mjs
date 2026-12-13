import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/** Settings and persistence use the real app, engine and store; only the provider is scripted. */
export async function appearanceSettings(app) {
  let { browser } = app
  const openAppearance = async () => {
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
    await browser.$('[aria-label="Motion"]').waitForDisplayed()
  }
  const saved = () =>
    until(
      async () => (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
      'appearance saved'
    )
  const chooseMotion = async (label, value) => {
    const option = browser.$('[aria-label="Motion"]').$(`button=${label}`)
    await option.click()
    await until(async () => (await option.getAttribute('data-state')) === 'on', `${label} motion selected`)
    await saved()
    assert.equal(await browser.execute(() => document.documentElement.dataset.motion ?? null), value)
  }
  const closeSettings = () => browser.$('button[aria-label="Close settings"]').click()
  const captureTransparency = async (name) => {
    const section = browser.$('section[aria-label="Transparency"]')
    await section.scrollIntoView()
    await browser.execute(() => {
      document.body.getBoundingClientRect()
      // Occluded WebKit can pause finite transitions at their previous visual state.
      for (const animation of document.getAnimations()) {
        if (animation.effect?.getTiming().iterations !== Infinity) {
          try {
            animation.finish()
          } catch {
            // Detached animations do not affect the capture.
          }
        }
      }
    })
    await section.saveScreenshot(join(app.output, `${name}.png`))
  }

  await openAppearance()
  assert.equal(await browser.$('[aria-label="Motion"]').$('button=Full').getAttribute('data-state'), 'on')
  assert.equal(await browser.execute(() => document.documentElement.dataset.motion), 'full')
  // Settings opens over the app, which stays mounted behind it, so a change shows on both at once (D-59).
  assert.equal(await browser.$('[data-slot="app-shell"]').isExisting(), true)
  const transparency = (label) => browser.$('[aria-label="Transparency"]').$(`button=${label}`)
  const windowOpaque = (value) =>
    until(
      async () => (await readFile(join(app.control, 'window-opaque'), 'utf8').catch(() => '')) === String(value),
      `native macOS window opacity is ${value}`
    )
  const translucency = () =>
    browser.execute(() => ({
      root: document.documentElement.dataset.windowMaterial ?? null,
      shell: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-translucent-sidebar') ?? false,
      settings: document.querySelector('[data-slot="settings-page"]')?.hasAttribute('data-translucent') ?? false
    }))
  assert.equal(await transparency('Off').getAttribute('data-state'), 'on')
  await windowOpaque(true)
  await transparency('40%').click()
  await saved()
  await until(async () => (await translucency()).root === 'medium', '40% transparency applied')
  assert.deepEqual(await translucency(), { root: 'medium', shell: true, settings: true })
  await windowOpaque(false)
  const backingHistory = () => readFile(join(app.control, 'window-backing-history'), 'utf8')
  const translucentHistory = await backingHistory()
  await transparency('60%').click()
  await saved()
  await until(async () => (await translucency()).root === 'high', '60% transparency applied')
  assert.deepEqual(await translucency(), { root: 'high', shell: true, settings: true })
  await transparency('80%').click()
  await saved()
  await until(async () => (await translucency()).root === 'max', '80% transparency applied')
  assert.deepEqual(await translucency(), { root: 'max', shell: true, settings: true })
  await chooseMotion('Reduced', 'reduced')
  await transparency('Off').click()
  await saved()
  await until(async () => (await translucency()).root === null, 'transparency off')
  assert.deepEqual(await translucency(), { root: null, shell: false, settings: false })
  await windowOpaque(true)
  assert.equal(
    await backingHistory(),
    translucentHistory + 'true\n',
    'stepping between 40/60/80% and changing motion keeps the live translucent window backing'
  )
  await closeSettings()

  await app.setup()
  await app.send('Keep working while I change the motion setting')
  await app.partial()
  const ring = browser.$('[data-slot="session-state-icon"] [data-slot="working-ring"]')
  const workingLabel = browser.$('[data-slot="turn-line"] > span')
  const dot = browser.$('[data-slot="session-tab"][data-current] [data-activity="working"] path:first-child')
  await ring.waitForExist()
  assert.equal(await browser.$('[data-slot="turn-line"] svg').isExisting(), false, 'working time is text alone')
  assert.equal((await dot.getCSSProperty('animation-name')).value, 'none')
  assert.equal((await ring.getCSSProperty('animation-name')).value, 'none')
  assert.equal((await workingLabel.getCSSProperty('animation-name')).value, 'none')
  const systemReduced = await browser.execute(() => matchMedia('(prefers-reduced-motion: reduce)').matches)
  app.result.systemReducedMotion = systemReduced
  await openAppearance()
  await chooseMotion('System', null)
  await closeSettings()
  assert.equal((await dot.getCSSProperty('animation-name')).value === 'none', systemReduced)
  await openAppearance()
  await chooseMotion('Full', 'full')
  await closeSettings()
  assert.equal((await workingLabel.getCSSProperty('animation-name')).value, 'none')
  assert.equal((await dot.getCSSProperty('animation-name')).value, 'work-arrival')
  assert.equal((await dot.getCSSProperty('animation-iteration-count')).value, 1)
  assert.equal((await ring.getCSSProperty('animation-name')).value, 'none')
  // A working Turn has no closing ring line (owner, 2026-11-27); the sidebar keeps the ring.
  await browser.$('[data-slot="session-state-icon"]').saveScreenshot(join(app.output, 'app-working-ring.png'))
  await app.gate('continue')
  await app.terminal('completed', { expand: false })

  await openAppearance()
  await chooseMotion('Reduced', 'reduced')
  await closeSettings()
  await app.close()
  await app.open()
  browser = app.browser
  await openAppearance()
  assert.equal(await browser.$('[aria-label="Motion"]').$('button=Reduced').getAttribute('data-state'), 'on')
  assert.equal(await browser.execute(() => document.documentElement.dataset.motion), 'reduced')

  for (const [label, theme] of [
    ['Light', 'light'],
    ['Dark', 'dark']
  ]) {
    await browser.$('[aria-label="Theme"]').$(`button=${label}`).click()
    await saved()
    await until(
      async () =>
        (await browser.execute(() => document.documentElement.classList.contains('dark'))) === (theme === 'dark'),
      `${theme} appearance applied`
    )
    await captureTransparency(`app-transparency-${theme}`)
  }
  await closeSettings()

  const origin = await browser.getUrl()
  for (const theme of ['light', 'dark']) {
    await browser.url(
      new URL(
        `/fixtures.html?file=components/settings/settings&state=appearance&bare=1&theme=${theme}&motion=reduced`,
        origin
      ).href
    )
    await browser.$('[data-fixture-root]').waitForExist({ timeout: 15000 })
    await browser.$('[aria-label="Motion"]').$('button=Reduced').click()
    await captureTransparency(`fixture-transparency-${theme}`)
  }
  await browser.url(origin)
  await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
  app.result.assertions.push(
    'Full is the default. System follows the webview media query, Full and Reduced override it on the one-shot working dot. The time and sidebar stay still, and Reduced persists across restart. Transparency is one choice that reaches the shell behind Settings and Settings itself, and its controls match in light and dark.'
  )
}
