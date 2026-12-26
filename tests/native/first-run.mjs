import assert from 'node:assert/strict'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/**
 * The first run on the real app, engine and an empty store; only the provider is scripted.
 * Acceptance builds skip the first run unless a case opts in, so this case opts in, walks the
 * four steps, and checks that a relaunch opens the app instead.
 */
export async function firstRun(app) {
  let { browser } = app
  const origin = await browser.getUrl()
  // The embedded driver answers a navigation before the new document loads (as codex-app's
  // reload says), so wait until the replaced document is gone before looking anything up.
  const optIn = async () => {
    await browser.execute(() => {
      sessionStorage.setItem('__BYTEBITE_CODE_FIRST_RUN__', '1')
      window.__bytebiteCodeReplacedDocument = true
    })
    await browser.url(origin)
    await until(
      () => browser.execute(() => window.__bytebiteCodeReplacedDocument !== true),
      'the opted-in document replaced the old one'
    )
  }
  const shot = async (name) => {
    // Occluded WebKit can pause finite transitions at their previous visual state.
    await browser.execute(() => {
      for (const animation of document.getAnimations())
        if (animation.effect?.getTiming().iterations !== Infinity) {
          try {
            animation.finish()
          } catch {
            // Detached animations do not affect the capture.
          }
        }
    })
    await browser.saveScreenshot(join(app.output, `${name}.png`))
  }

  try {
    await optIn()
    const onboarding = browser.$('[data-slot="onboarding"]')
    await onboarding.waitForDisplayed({ timeout: 15000 })
    assert.equal(await browser.$('[data-engine-ready]').isExisting(), false, 'the app waits behind the first run')
    await browser.$('h1=Welcome to ByteBite Code').waitForDisplayed()
    await shot('first-run-welcome')
    // The ocean rests while the window is not focused, as this one may be; told it is, it moves.
    await browser.$('[data-slot="scene-backdrop"]').waitForDisplayed()
    await browser.execute(() => {
      document.hasFocus = () => true
      window.dispatchEvent(new Event('focus'))
    })
    const sea = await browser.takeScreenshot()
    await until(async () => (await browser.takeScreenshot()) !== sea, 'the ocean moves beside the steps')
    await browser.execute(() => {
      delete document.hasFocus
      window.dispatchEvent(new Event('blur'))
    })
    await browser.$('button*=Get started').click()

    // The scripted Codex check runs on the engine's startup checks; its row turns Ready.
    const agents = browser.$('section[aria-label="Agents"]')
    await agents.waitForDisplayed()
    await until(async () => (await agents.$$('li*=Ready').length) > 0, 'an agent is ready')
    const rows = await agents.$$('li').map((row) => row.getText())
    app.result.firstRunAgents = rows
    assert.ok(
      rows.some((row) => row.includes('Codex')),
      `the Codex row is listed: ${rows.join(' | ')}`
    )
    const continueButton = browser.$('button=Continue')
    await until(() => continueButton.isEnabled(), 'Continue enabled')
    await shot('first-run-agents')

    // The list is the user's: an agent leaves it and comes back without leaving the first run.
    await agents.$('button[aria-label="Remove Codex"]').click()
    const removed = browser.$('section[aria-label="Removed agents"]')
    await removed.$('button[aria-label="Add Codex"]').waitForDisplayed()
    assert.equal(await agents.$('button[aria-label="Remove Codex"]').isExisting(), false)
    await shot('first-run-agent-removed')
    await removed.$('button[aria-label="Add Codex"]').click()
    await agents.$('button[aria-label="Remove Codex"]').waitForDisplayed()
    assert.equal(await removed.isExisting(), false)
    await until(async () => (await agents.$$('li*=Ready').length) > 0, 'the agent is ready again')
    await until(() => continueButton.isEnabled(), 'Continue enabled again')
    await continueButton.click()

    await browser.$('h1=Use your sessions anywhere').waitForDisplayed()
    await browser.$('button=Create account').waitForDisplayed({ timeout: 15000 })
    await shot('first-run-account')
    await browser.$('button=Skip for now').click()

    await browser.$('h1=Make it yours').waitForDisplayed()
    await browser.$('[aria-label="Theme"]').$('button=Dark').click()
    await until(() => browser.execute(() => document.documentElement.classList.contains('dark')), 'dark theme applied')
    const cursor = browser.$('[aria-label="Preferred editor"]').$('button=Cursor')
    await cursor.click()
    await until(async () => (await cursor.getAttribute('data-state')) === 'on', 'Cursor selected')
    await shot('first-run-basics')
    await browser.$('button*=Start using ByteBite Code').click()

    await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    assert.equal(await onboarding.isExisting(), false)

    // A relaunch opens the app; the finished first run and its choices stay saved.
    await app.close()
    await app.open()
    browser = app.browser
    await optIn()
    await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    assert.equal(await browser.$('[data-slot="onboarding"]').isExisting(), false, 'no first run after finishing')
    await until(
      () => browser.execute(() => document.documentElement.classList.contains('dark')),
      'the saved Dark theme applied after relaunch'
    )
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$('button=General').click()
    await browser.$('button[aria-label="Preferred editor, Cursor"]').waitForDisplayed()
    await browser.$('button[aria-label="Close settings"]').click()
  } finally {
    await app.browser?.execute(() => sessionStorage.removeItem('__BYTEBITE_CODE_FIRST_RUN__')).catch(() => undefined)
  }
  app.result.assertions.push(
    'An empty store opens the first run before the app, with the ocean moving beside its steps. The scripted Codex shows Ready, is removed and added back, account creation can be skipped, Dark and Cursor save from the basics, and finishing opens the app. After a relaunch the app opens directly with Dark and Cursor kept.'
  )
}
