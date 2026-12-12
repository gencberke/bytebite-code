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
  const refresh = browser.$('button[aria-label="Refresh usage limits"]')
  await app.gate('usage-reset')
  await refresh.click()
  await until(async () => /^Session1%left.*Refills in1m/.test(await card('Session')), 'nearly spent window')
  await rm(join(app.control, 'usage-reset'))
  assert.equal(await reads(), 3)
  assert.match(await icon.getAttribute('class'), /text-destructive/)
  await shot(app, 'usage-beforeRefill', { keepFocus: true })
  const planVisible = await browser.execute(() => {
    const plan = document.querySelector('section[aria-label="Codex"] h3 > span:last-child')
    const rect = plan.getBoundingClientRect()
    return (
      plan.textContent === 'Plus' &&
      plan.contains(document.elementFromPoint(rect.right - 2, rect.top + rect.height / 2))
    )
  })
  assert.ok(planVisible, 'the Refresh tooltip must leave the plan name readable')
  await until(async () => /^Session100%left/.test(await card('Session')), 'refill between minute ticks', 15000)
  assert.doesNotMatch(await card('Session'), /Refills in/)
  assert.doesNotMatch(await icon.getAttribute('class'), /text-destructive/)
  assert.match(await card('Weekly'), /^Weekly93%left.*Refills in/)
  assert.equal(await reads(), 3, 'the local reset must not contact the provider')
  await shot(app, 'usage-afterRefill', { keepFocus: true })
  await refresh.click()
  await until(async () => /^Session58%left/.test(await card('Session')), 'a new read replaces the reset estimate')
  assert.equal(await reads(), 4)
  app.result.assertions.push(
    'Opening reads Codex Plus again. Refresh shows Session 1%, then the reset clears the warning and shows 100% without a read. Weekly stays at 93%. A fresh read restores Session 58%.'
  )
}
