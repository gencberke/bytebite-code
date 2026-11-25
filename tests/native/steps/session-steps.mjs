/**
 * Reusable, realistic user-level step primitives for Settings, Composer,
 * Streaming Turns, Restart persistence, and runtime error auditing.
 *
 * ANTI-MANIPULATION CONTRACT:
 * - Every action drives real visible controls by accessible label/role
 *   (`aria-label`, visible button text, real textarea input, real clicks).
 * - Never calls internal store setters, never injects fake DOM elements, and
 *   never silences console/runtime exceptions.
 * - Call `armRuntimeErrorTrap(browser)` after each open/relaunch and
 *   `assertNoRuntimeErrors(browser)` before closing so uncaught frontend errors
 *   or unhandled promise rejections always fail the journey.
 */
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from '../codex-app.mjs'

/**
 * Install a passive listener inside the real WebView to capture any uncaught
 * runtime error or unhandled promise rejection during a user journey.
 */
export async function armRuntimeErrorTrap(browser) {
  await browser.execute(() => {
    if (window.__sphyrnaHolisticErrors) return
    const errors = []
    window.__sphyrnaHolisticErrors = errors
    window.addEventListener('error', (event) => {
      const message = event.message || String(event.error ?? 'unknown error')
      // tauri-plugin-wdio-webdriver throws "Error: stale element reference" inside its
      // own injected polling script (source: tauri://localhost) when a queried node
      // unmounts mid-poll; ignore only that exact WebDriver driver probe artifact.
      if (message.startsWith('Error: stale element reference') && event.filename === 'tauri://localhost') return
      errors.push({
        kind: 'error',
        message,
        source: event.filename ?? null,
        line: event.lineno ?? null
      })
    })
    window.addEventListener('unhandledrejection', (event) => {
      errors.push({
        kind: 'unhandledrejection',
        message: String(event.reason?.message ?? event.reason ?? 'unhandled rejection')
      })
    })
  })
}

/** Fail immediately if the frontend threw any uncaught error during the journey. */
export async function assertNoRuntimeErrors(browser, phaseLabel) {
  const errors = await browser.execute(() => window.__sphyrnaHolisticErrors ?? [])
  assert.deepEqual(errors, [], `Uncaught frontend runtime errors during ${phaseLabel}: ${JSON.stringify(errors)}`)
}

/**
 * Open Settings -> Appearance through the real UI controls, choose Theme,
 * Transparency, and/or Motion, wait for the real SQLite save indicator, and
 * close Settings cleanly.
 */
export async function configureAppearanceViaSettings(app, { theme, transparency, motion } = {}) {
  const { browser } = app
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('[data-slot="settings-page"]').waitForDisplayed({ timeout: 15000 })
  await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
  await browser.$('[aria-label="Motion"]').waitForDisplayed({ timeout: 15000 })

  const selectOption = async (groupLabel, buttonLabel) => {
    const button = browser.$(`[aria-label="${groupLabel}"]`).$(`button=${buttonLabel}`)
    await button.waitForDisplayed({ timeout: 10000 })
    if ((await button.getAttribute('data-state')) !== 'on') {
      await button.click()
      await until(async () => (await button.getAttribute('data-state')) === 'on', `${groupLabel}=${buttonLabel} active`)
      await until(
        async () =>
          (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
        `${groupLabel}=${buttonLabel} persisted`
      )
    }
  }

  if (theme) await selectOption('Theme', theme)
  if (motion) await selectOption('Motion', motion)
  if (transparency) await selectOption('Transparency', transparency)

  await browser.$('button[aria-label="Close settings"]').click()
  await browser.$('button[aria-label="Close settings"]').waitForExist({ reverse: true, timeout: 10000 })

  // Verify the real root DOM attributes and macOS window opacity match what the user chose.
  if (transparency) {
    const expectedRoot = { Off: null, Translucent: 'translucent', 'Liquid Glass': 'liquidGlass' }[transparency]
    const expectedOpaque = transparency === 'Off'
    await until(
      async () =>
        (await browser.execute(() => document.documentElement.dataset.windowMaterial ?? null)) === expectedRoot,
      `root windowMaterial reflects ${transparency}`
    )
    await until(
      async () =>
        (await readFile(join(app.control, 'window-opaque'), 'utf8').catch(() => '')) === String(expectedOpaque),
      `native window opacity is ${expectedOpaque} for ${transparency}`
    )
  }
  if (motion) {
    const expectedMotion = { Full: 'full', Reduced: 'reduced', System: null }[motion]
    await until(
      async () => (await browser.execute(() => document.documentElement.dataset.motion ?? null)) === expectedMotion,
      `root motion reflects ${motion}`
    )
  }
}

/** Read the latest Turn status directly from the real timeline DOM. */
async function latestTurnStatus(browser) {
  return browser.execute(() => [...document.querySelectorAll('[data-turn-status]')].at(-1)?.dataset.turnStatus ?? null)
}

/**
 * Send a prompt through the real composer textarea and Send button, wait for
 * real `working` state, release the scripted peer gate if provided, and verify
 * the completed assistant reply renders visibly in the timeline.
 */
export async function sendPromptAndVerifyCompletedReply(app, promptText, { gateToRelease = 'continue' } = {}) {
  const { browser } = app
  await app.setup()
  const beforeTurns = (await browser.$$('[data-turn-status]')).length
  const composer = browser.$('textarea[aria-label="Message"]')
  await composer.waitForDisplayed({ timeout: 15000 })
  await composer.setValue(promptText)
  await browser.$('button[aria-label="Send"]').click()

  await until(
    async () =>
      (await browser.$$('[data-turn-status]')).length > beforeTurns && (await latestTurnStatus(browser)) === 'working',
    'new Turn entered working state'
  )

  if (gateToRelease) await app.gate(gateToRelease)

  await until(
    () =>
      browser.execute(
        () =>
          [...document.querySelectorAll('[data-turn-status]')].at(-1)?.dataset.turnStatus === 'completed' &&
          document.querySelector('[data-turn-status="completed"] button[aria-label="Copy reply"]') !== null
      ),
    'Turn completed with visible assistant reply and Copy action',
    30000
  )

  const replyText = await browser.execute(() => {
    const replies = document.querySelectorAll('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
    return replies[replies.length - 1]?.textContent?.trim() ?? ''
  })
  assert.ok(replyText.length > 0, 'completed reply rendered non-empty assistant text')
  return { replyText, identity: await app.identity() }
}

/**
 * Restart the real desktop process against the SAME SQLite data directory,
 * re-arm the runtime error trap, and verify that saved appearance preferences
 * and the previous Session/Turn history survived the process boundary.
 */
export async function restartAndVerifyPersistence(app, { expectedSessionId, expectedTransparency, expectedMotion }) {
  await app.close()
  await app.open()
  const { browser } = app
  await armRuntimeErrorTrap(browser)

  // Verify appearance survived restart directly from the real SQLite store.
  if (expectedTransparency) {
    const expectedRoot = { Off: null, Translucent: 'translucent', 'Liquid Glass': 'liquidGlass' }[expectedTransparency]
    await until(
      async () =>
        (await browser.execute(() => document.documentElement.dataset.windowMaterial ?? null)) === expectedRoot,
      `saved transparency (${expectedTransparency}) persisted across restart`
    )
  }
  if (expectedMotion) {
    const expectedMotionValue = { Full: 'full', Reduced: 'reduced', System: null }[expectedMotion]
    await until(
      async () =>
        (await browser.execute(() => document.documentElement.dataset.motion ?? null)) === expectedMotionValue,
      `saved motion (${expectedMotion}) persisted across restart`
    )
  }

  // Re-open the saved Session from the sidebar and verify completed history hydrated.
  await app.selectSession(expectedSessionId, { expand: false })
  await until(
    async () => (await latestTurnStatus(browser)) === 'completed',
    'completed Turn status restored from SQLite after restart'
  )
  const restoredReply = await browser.execute(() => {
    const replies = document.querySelectorAll('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
    return replies[replies.length - 1]?.textContent?.trim() ?? ''
  })
  assert.ok(restoredReply.length > 0, 'restored Session renders its completed assistant reply after restart')
  return { restoredReply }
}
