import assert from 'node:assert/strict'
import { rm } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { passiveStartup } from './durable-history.mjs'

const states = ['beforeRefill', 'afterRefill']
export const usageComparison = {
  fixtures: states.map((state) => ['status-bar/status-bar', state]),
  pairs: states.map((state) => ({
    id: `usage-${state}`,
    design: [`status-bar_status-bar-${state}`, 'statusPopover'],
    app: [`usage-${state}`, 'statusPopover'],
    labels: ['Fixture', 'Test app']
  }))
}

/**
 * The status bar's Usage popover over the engine's real usage read (GEN-113). Only the Codex
 * executable is scripted: it reports a 5-hour window at 42% used and a weekly one at 7%.
 */
export async function usageLimits(app, { shot }) {
  const { browser } = app
  const icon = browser.$('[data-slot="status-bar"] button[aria-label="Usage"]')
  await icon.waitForDisplayed({ timeout: 30000 })
  const reads = async () =>
    (await app.records()).filter(
      (record) => record.direction === 'out' && record.message.method === 'account/rateLimits/read'
    ).length
  await passiveStartup(app, [])
  assert.equal(await reads(), 1)
  await icon.click()
  await until(async () => (await reads()) === 2, 'opening requests fresh limits')
  const codex = browser.$('section[aria-label="Codex"]')
  await until(async () => (await codex.isExisting()) && /58%/.test(await codex.getText()), 'Codex limits shown', 30000)
  const disclosure = codex.$('button[aria-expanded]')
  assert.equal(await disclosure.getAttribute('aria-expanded'), 'false')
  assert.match(await disclosure.getText(), /58% left/)
  const header = await disclosure.getText()
  await disclosure.click()
  const card = (label) => codex.$(`section[aria-label="${label}"]`).getProperty('textContent')
  app.result.usageText = { header, session: await card('Session'), weekly: await card('Weekly') }
  assert.match(header, /Plus/, `the plan is worded: ${header}`)
  assert.match(
    app.result.usageText.session,
    /^Session.*58% left/,
    `the session window shows what is left: ${app.result.usageText.session}`
  )
  assert.match(
    app.result.usageText.weekly,
    /^Weekly.*93% left/,
    `the weekly window shows what is left: ${app.result.usageText.weekly}`
  )
  await shot(app, 'usage-limits', { keepFocus: true })
  const refresh = browser.$('button[aria-label="Refresh usage limits"]')
  await app.gate('usage-reset')
  await refresh.click()
  await until(async () => /^SessionRefills in.*1% left1m/.test(await card('Session')), 'nearly spent window')
  await rm(join(app.control, 'usage-reset'))
  assert.equal(await reads(), 3)
  assert.match(await icon.getAttribute('class'), /text-destructive/)
  await disclosure.click()
  assert.match(await disclosure.getText(), /1% left/)
  await shot(app, 'usage-beforeRefill', { keepFocus: true })
  const planVisible = await browser.execute(() => {
    const plan = document.querySelector('section[aria-label="Codex"] [data-slot="usage-plan"]')
    const rect = plan.getBoundingClientRect()
    return (
      plan.textContent === 'Plus' &&
      plan.contains(document.elementFromPoint(rect.right - 2, rect.top + rect.height / 2))
    )
  })
  assert.ok(planVisible, 'the Refresh tooltip must leave the plan name readable')
  await until(async () => /93% left/.test(await disclosure.getText()), 'Weekly becomes lowest after reset', 15000)
  await shot(app, 'usage-afterRefill', { keepFocus: true })
  await disclosure.click()
  assert.match(await card('Session'), /^Session.*100% left/)
  assert.doesNotMatch(await card('Session'), /Refills in/)
  assert.doesNotMatch(await icon.getAttribute('class'), /text-destructive/)
  assert.match(await card('Weekly'), /^WeeklyRefills in.*93% left/)
  assert.equal(await reads(), 3, 'the local reset must not contact the provider')
  await refresh.click()
  await until(async () => /^Session.*58% left/.test(await card('Session')), 'a new read replaces the reset estimate')
  assert.equal(await reads(), 4)
  app.result.assertions.push(
    'Opening reads Codex Plus again. Refresh shows Session 1%, then the reset clears the warning and shows 100% without a read. Weekly stays at 93%. A fresh read restores Session 58%.'
  )
}
