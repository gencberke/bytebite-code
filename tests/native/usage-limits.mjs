import assert from 'node:assert/strict'
import { until } from './codex-app.mjs'

/**
 * The status bar's Usage popover over the engine's real usage read (GEN-113). Only the Codex
 * executable is scripted: it reports a 5-hour window at 42% used and a weekly one at 7%.
 */
export async function usageLimits(app, { shot }) {
  const { browser } = app
  const icon = browser.$('[data-slot="status-bar"] button[aria-label="Usage"]')
  await icon.waitForDisplayed({ timeout: 30000 })
  await icon.click()
  const codex = browser.$('section[aria-label="Codex"]')
  await until(async () => (await codex.isExisting()) && /58%/.test(await codex.getText()), 'Codex limits shown', 30000)
  // textContent keeps every word in order without layout-dependent line breaks.
  const card = (label) =>
    browser.execute(
      (label) =>
        [...document.querySelectorAll('section[aria-label="Codex"] > div')]
          .map((element) => element.textContent ?? '')
          .find((text) => text.startsWith(label)) ?? '',
      label
    )
  const header = await browser.execute(
    () => document.querySelector('section[aria-label="Codex"] h3')?.textContent ?? ''
  )
  app.result.usageText = { header, session: await card('Session'), weekly: await card('Weekly') }
  assert.match(header, /Plus/, `the plan is worded: ${header}`)
  assert.match(
    app.result.usageText.session,
    /^Session58%left/,
    `the session window shows what is left: ${app.result.usageText.session}`
  )
  assert.match(
    app.result.usageText.weekly,
    /^Weekly93%left/,
    `the weekly window shows what is left: ${app.result.usageText.weekly}`
  )
  await shot(app, 'usage-limits', { keepFocus: true })
  await browser.$('button[aria-label="Refresh usage limits"]').click()
  await until(async () => /58%/.test(await codex.getText()), 'limits still shown after Refresh')
  app.result.assertions.push(
    'The Usage icon opens the compact limits popover from the engine read: Codex Plus, Session 58% left, Weekly 93% left; Refresh keeps them.'
  )
}
