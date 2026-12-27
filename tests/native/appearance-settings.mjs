import { chooseScene, chooseSetting, sceneTile } from './steps/settings-steps.mjs'
import assert from 'node:assert/strict'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/** Settings and persistence use the real app, engine and store; only the provider is scripted. */
export async function appearanceSettings(app) {
  let { browser } = app
  const openPage = async (page, setting) => {
    if (!(await browser.$('[data-slot="settings-page"]').isExisting()))
      await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$(`button=${page}`).click()
    await browser.$(`button[aria-label^="${setting}, "]`).waitForDisplayed()
  }
  const chosen = (name) =>
    until(async () => (await sceneTile(browser, name).getAttribute('aria-checked')) === 'true', `${name} is chosen`)
  const openAppearance = () => openPage('Appearance', 'Motion')
  const openScene = async () => {
    if (!(await browser.$('[data-slot="settings-page"]').isExisting()))
      await browser.$('button[aria-label="Settings"]').click()
    await browser.$('aside[aria-label="Settings pages"]').$('button=Scene').click()
    await browser.$('[data-slot="scene-preview"]').waitForDisplayed()
  }
  const saved = () =>
    until(
      async () => (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
      'appearance saved'
    )
  const chooseMotion = async (label, value) => {
    await chooseSetting(browser, 'Motion', label)
    await browser.$(`button[aria-label="Motion, ${label}"]`).waitForDisplayed()
    await saved()
    assert.equal(await browser.execute(() => document.documentElement.dataset.motion ?? null), value)
  }
  const closeSettings = () => browser.$('button[aria-label="Close settings"]').click()
  const captureText = async (name) => {
    const section = browser.$('section[aria-label="Text"]')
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

  const colors = () => browser.$('button[aria-label="Provider colors"]')
  await openAppearance()
  assert.equal(await colors().getAttribute('aria-checked'), 'true')
  await colors().click()
  await saved()
  assert.equal(await browser.execute(() => document.documentElement.dataset.providerColors), 'off')
  await browser.$('button[aria-label="Motion, Full"]').waitForDisplayed()
  assert.equal(await browser.execute(() => document.documentElement.dataset.motion), 'full')
  // Settings covers the main frame in its own tab; the sidebar beside it shows a change at once.
  assert.equal(await browser.$('[data-slot="app-shell"]').isExisting(), true)
  // Only the Cocoa host records its native window backing. The renderer
  // assertions run on all three desktops, including each opacity transition.
  const cocoa = process.platform === 'darwin'
  const windowOpaque = (value) =>
    until(
      async () => (await readFile(join(app.control, 'window-opaque'), 'utf8').catch(() => '')) === String(value),
      `native macOS window opacity is ${value}`
    )
  const translucency = () =>
    browser.execute(() => ({
      root: document.documentElement.dataset.windowMaterial ?? null,
      shell: document.querySelector('[data-slot="app-shell"]')?.hasAttribute('data-translucent-sidebar') ?? false,
      settings: document.querySelector('[data-slot="frame-cover"]')?.hasAttribute('data-translucent') ?? false
    }))
  await browser.$('button[aria-label="Transparency, Off"]').waitForDisplayed()
  if (cocoa) await windowOpaque(true)
  await chooseSetting(browser, 'Transparency', '40%')
  await saved()
  await until(async () => (await translucency()).root === 'medium', '40% transparency applied')
  assert.deepEqual(await translucency(), { root: 'medium', shell: true, settings: true })
  if (cocoa) await windowOpaque(false)
  const backingHistory = () => readFile(join(app.control, 'window-backing-history'), 'utf8')
  const translucentHistory = cocoa ? await backingHistory() : null
  await chooseSetting(browser, 'Transparency', '60%')
  await saved()
  await until(async () => (await translucency()).root === 'high', '60% transparency applied')
  assert.deepEqual(await translucency(), { root: 'high', shell: true, settings: true })
  await chooseSetting(browser, 'Transparency', '80%')
  await saved()
  await until(async () => (await translucency()).root === 'max', '80% transparency applied')
  assert.deepEqual(await translucency(), { root: 'max', shell: true, settings: true })
  await chooseSetting(browser, 'Transparency', '20%')
  await saved()
  await until(async () => (await translucency()).root === 'low', '20% transparency applied')
  assert.deepEqual(await translucency(), { root: 'low', shell: true, settings: true })
  await chooseMotion('Reduced', 'reduced')
  await chooseSetting(browser, 'Transparency', 'Off')
  await saved()
  await until(async () => (await translucency()).root === null, 'transparency off')
  assert.deepEqual(await translucency(), { root: null, shell: false, settings: false })
  if (cocoa) await windowOpaque(true)
  if (cocoa)
    assert.equal(
      await backingHistory(),
      translucentHistory + 'true\n',
      'stepping between 20/40/60/80% and changing motion keeps the live translucent window backing'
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

  // A theme, the user's own accent, the conversation's own type and the card's layout survive a restart.
  const radio = (group, name) => browser.$(`[role="radiogroup"][aria-label="${group}"] [aria-label="${name}"]`)
  const drawn = () =>
    browser.execute(() => {
      const size = (selector) => getComputedStyle(document.querySelector(selector)).fontSize
      return {
        accent: document.documentElement.style.getPropertyValue('--theme-accent'),
        side: getComputedStyle(document.querySelector('[data-slot="app-shell"]')).backgroundColor,
        conversation: size('[data-text-area="conversation"] textarea'),
        sidebar: size('nav[aria-label="Sidebar"] button')
      }
    })
  await openAppearance()
  await browser.$('[role="radiogroup"][aria-label="Theme"]').$('button=Ember').click()
  await saved()
  await browser.$('input[aria-label="Accent color value"]').setValue('#ff5fa2')
  await browser.$('input[aria-label="Sidebar color value"]').setValue('#efe3d2')
  await browser.$('button[aria-label="Larger conversation text"]').click()
  await browser.$('button[aria-label="Larger conversation text"]').click()
  await saved()
  await browser.saveScreenshot(join(app.output, 'app-appearance.png'))
  await openPage('Sidebar', 'Harness icon')
  await chooseSetting(browser, 'View', 'Activity')
  await chooseSetting(browser, 'Harness icon', 'Bottom right')
  await radio('Session cards', 'Details first').click()
  await browser.saveScreenshot(join(app.output, 'app-sidebar-settings.png'))
  await closeSettings()
  const looks = await drawn()
  assert.deepEqual(
    { accent: looks.accent, sidebar: looks.sidebar, side: looks.side },
    { accent: '#ff5fa2', sidebar: '14px', side: 'rgb(239, 227, 210)' }
  )
  assert.notEqual(looks.conversation, looks.sidebar, 'the conversation has a size of its own')
  await browser.saveScreenshot(join(app.output, 'app-own-colors-session.png'))

  await openScene()
  await chosen('Ocean')
  await chooseScene(browser, 'Orbit')
  await saved()
  await openAppearance()
  await chooseMotion('Reduced', 'reduced')
  await closeSettings()
  await app.close()
  await app.open()
  browser = app.browser
  const reopened = await drawn()
  assert.deepEqual([reopened.accent, reopened.side], [looks.accent, looks.side])
  await openPage('Sidebar', 'Harness icon')
  await browser.$('button[aria-label="Harness icon, Bottom right"]').waitForDisplayed()
  assert.equal(await radio('Session cards', 'Details first').getAttribute('aria-checked'), 'true')
  await openScene()
  await chosen('Orbit')
  await openAppearance()
  await browser.$('button[aria-label="Motion, Reduced"]').waitForDisplayed()
  assert.equal(await browser.execute(() => document.documentElement.dataset.motion), 'reduced')

  assert.equal(await colors().getAttribute('aria-checked'), 'false')
  assert.equal(await browser.execute(() => document.documentElement.dataset.providerColors), 'off')
  await colors().click()
  await saved()
  assert.equal(await browser.execute(() => document.documentElement.hasAttribute('data-provider-colors')), false)

  for (const [label, theme] of [
    ['Light', 'light'],
    ['Dark', 'dark']
  ]) {
    await chooseSetting(browser, 'Mode', label)
    await saved()
    await until(
      async () =>
        (await browser.execute(() => document.documentElement.classList.contains('dark'))) === (theme === 'dark'),
      `${theme} appearance applied`
    )
    await browser.$('section[aria-label="Theme"]').saveScreenshot(join(app.output, `app-theme-${theme}.png`))
    await captureText(`app-text-${theme}`)
  }
  await openScene()
  for (const scene of ['Orbit', 'Koi pond', 'Meadow', 'Migration', 'Worm Road', 'Ocean']) {
    await chooseScene(browser, scene)
    await saved()
    await closeSettings()
    await browser.$('button[aria-label="New session tab"]').click()
    await browser.$('canvas[data-slot="scene-backdrop"]').waitForDisplayed()
    await browser.saveScreenshot(join(app.output, `app-scene-${scene.toLowerCase().replace(' ', '-')}.png`))
    await openScene()
  }

  // A file put in the scenes folder joins the list, a wrong one is explained, and the choice
  // survives a restart. With its file gone, the ocean draws and the choice keeps its place.
  const folder = join(app.dataDir, 'scenes')
  const orbit = new URL('../../apps/desktop/src/components/brand/scenes/orbit.json', import.meta.url)
  const own = { ...JSON.parse(await readFile(orbit, 'utf8')), name: 'Night Shift' }
  await closeSettings()
  await mkdir(folder, { recursive: true })
  await writeFile(join(folder, 'night-shift.json'), JSON.stringify(own))
  await writeFile(join(folder, 'broken.json'), JSON.stringify({ ...own, field: 'lava' }))
  await openScene()
  await browser.$('p*=broken.json: field must be one of').waitForDisplayed()
  await browser.$('button=Copy prompt').waitForDisplayed()
  await browser.$('button=Copy prompt').scrollIntoView({ block: 'center' })
  await browser.saveScreenshot(join(app.output, 'app-own-scene-settings.png'))
  await chooseScene(browser, 'Night Shift')
  await saved()
  await closeSettings()
  await app.close()
  await app.open()
  browser = app.browser
  await browser.$('button[aria-label="New session tab"]').click()
  await browser.$('canvas[data-slot="scene-backdrop"]').waitForDisplayed()
  await browser.saveScreenshot(join(app.output, 'app-scene-own.png'))
  await rm(join(folder, 'night-shift.json'))
  await openScene()
  await chosen('night-shift.json (unavailable)')
  await closeSettings()
  await browser.$('canvas[data-slot="scene-backdrop"]').waitForDisplayed()
  await browser.saveScreenshot(join(app.output, 'app-scene-own-missing.png'))

  // The scene joins an open Session only when asked to, with its movement and strength, and None
  // leaves both surfaces plain.
  const scene = () => browser.$('canvas[data-slot="scene-backdrop"]')
  const session = () => browser.$('[data-slot="session-view"]')
  const openSession = async () => {
    await browser.$('[role="button"][aria-label^="Keep working while I change"]').click()
    await session().waitForDisplayed()
  }
  await openSession()
  await scene().waitForExist({ reverse: true })
  await openScene()
  await chooseScene(browser, 'Orbit')
  await chooseSetting(browser, 'Scene movement', 'Lively')
  await chooseSetting(browser, 'Scene strength', 'Bold')
  await chooseSetting(browser, 'Behind text', 'Faded')
  await saved()
  await browser.saveScreenshot(join(app.output, 'app-scene-behind-text.png'))
  await chooseSetting(browser, 'Behind text', 'Clear')
  await browser.$('button[aria-label="Show in sessions"]').click()
  await saved()
  await browser.$('section[aria-label="Scene"]').scrollIntoView()
  await browser.saveScreenshot(join(app.output, 'app-scene-settings.png'))
  await closeSettings()
  await session().waitForDisplayed()
  await scene().waitForDisplayed()
  await browser.saveScreenshot(join(app.output, 'app-scene-in-session.png'))
  const { width, height } = await browser.getWindowSize()
  await browser.setWindowSize(1700, 950)
  await until(
    () =>
      browser.execute(() => {
        const [left, right] = document.querySelectorAll('canvas[data-slot="scene-backdrop"]')
        if (!left || !right) return false
        const view = left.parentElement.getBoundingClientRect()
        const a = left.getBoundingClientRect()
        const b = right.getBoundingClientRect()
        return (
          view.width > 1300 &&
          a.width > 0 &&
          b.width > 0 &&
          a.left <= view.left &&
          b.right >= view.right &&
          b.left - a.right > view.width / 3 &&
          left.width + right.width < view.width * devicePixelRatio * 0.7
        )
      }),
    'the scene reaches both edges without allocating the middle of the widened conversation'
  )
  await browser.saveScreenshot(join(app.output, 'app-scene-in-wide-session.png'))
  await browser.setWindowSize(width, height)
  await openScene()
  await chooseScene(browser, 'None')
  await saved()
  await browser.$('button[aria-label^="Scene movement, "]').waitForExist({ reverse: true })
  await closeSettings()
  await session().waitForDisplayed()
  await scene().waitForExist({ reverse: true })
  await browser.$('nav[aria-label="Sidebar"]').$('button*=New session').click()
  await browser.$('[data-slot="new-session"]').waitForDisplayed()
  assert.equal(await scene().isExisting(), false, 'New session without a scene has no canvas')
  await browser.saveScreenshot(join(app.output, 'app-scene-none.png'))

  const origin = await browser.getUrl()
  for (const theme of ['light', 'dark']) {
    await browser.url(
      new URL(
        `/fixtures.html?file=components/settings/settings&state=appearance&bare=1&theme=${theme}&motion=reduced`,
        origin
      ).href
    )
    await browser.$('[data-fixture-root]').waitForExist({ timeout: 15000 })
    await chooseSetting(browser, 'Motion', 'Reduced')
    await browser.$('section[aria-label="Theme"]').saveScreenshot(join(app.output, `fixture-theme-${theme}.png`))
    await captureText(`fixture-text-${theme}`)
  }
  await browser.url(origin)
  await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
  app.result.assertions.push(
    'A theme, own accent and sidebar color, conversation size, card layout and harness place are applied and persist across restart. Full is the default. System follows the webview media query, Full and Reduced override it on the one-shot working dot. The time and sidebar stay still, and Reduced persists across restart, as does the New session scene, each of which draws. A scene file in the data folder is offered, drawn after a restart and replaced by the ocean once removed; a wrong one is explained. The scene plays beside an open conversation only when chosen, and None leaves both plain. Transparency is one choice that reaches the shell behind Settings and Settings itself, and its controls match in light and dark.'
  )
}
