import assert from 'node:assert/strict'
import { until } from './codex-app.mjs'

/**
 * Settings → Usage over the engine's real reads (GEN-210). Only the Codex executable is scripted,
 * so the plan limits are known (Session 58% left) but the session history is whatever the test
 * home holds: the case asserts an honest read (figures, an empty period or a named source state)
 * rather than numbers it cannot know.
 */
export async function usagePage(app, { shot }) {
  const { browser } = app
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Usage').click()
  await browser.$('h1=Usage').waitForDisplayed()
  const tabs = browser.$('[aria-label="Usage view"]')
  await tabs.waitForDisplayed()
  assert.deepEqual(
    await browser.execute(() =>
      [...document.querySelectorAll('[aria-label="Usage view"] button')].map((button) => button.textContent)
    ),
    ['Cost', 'Tokens', 'Limits']
  )

  // Limits opens first, as in T3 Code: the same cards as the status bar's popover.
  const codex = browser.$('[data-slot="usage-page"] section[aria-label="Codex"]')
  await until(async () => (await codex.isExisting()) && /58%/.test(await codex.getText()), 'Codex limits shown', 30000)
  app.result.usageLimitsText = await browser.execute(
    () => document.querySelector('[data-slot="usage-page"] section[aria-label="Codex"]')?.textContent ?? ''
  )
  assert.match(app.result.usageLimitsText, /Session58%left/, `the session card: ${app.result.usageLimitsText}`)
  await shot(app, 'usage-page-limits')

  await tabs.$('button=Cost').click()
  const settled = () =>
    browser.execute(() => {
      const page = document.querySelector('[data-slot="usage-page"]')
      const text = page?.textContent ?? ''
      if (text.includes('Reading usage')) return undefined
      return {
        total: page?.querySelector('[data-slot="usage-total"]')?.textContent ?? null,
        failed: text.includes('could not be read.'),
        empty: text.includes('No provider session history in this period.'),
        sources: [...(page?.querySelectorAll('[data-source-state]') ?? [])].map((item) =>
          item.getAttribute('data-source-state')
        ),
        period: document.querySelector('[aria-label="Usage period"] [data-state="on"]')?.textContent ?? null
      }
    })
  await until(async () => Boolean(await settled()), 'the history read finished', 60000)
  const cost = await settled()
  app.result.usageHistory = cost
  assert.equal(cost.failed, false, 'the history read did not fail')
  assert.match(cost.total ?? '', /^\$\d[\d,]*\.\d\d$/, `the total is an estimate in dollars: ${cost.total}`)
  assert.equal(cost.period, '30 days')
  await shot(app, 'usage-page-cost')

  await browser.$('[aria-label="Usage period"]').$('button=7 days').click()
  await until(async () => (await settled())?.period === '7 days', 'the 7-day period was read')
  await tabs.$('button=Tokens').click()
  await until(async () => /^\d/.test((await settled())?.total ?? ''), 'the token total shown')
  await browser.$('button[aria-label="Refresh usage"]').click()
  await until(async () => Boolean(await settled()), 'Refresh read again', 60000)
  await shot(app, 'usage-page-tokens')
  await browser.$('button[aria-label="Close settings"]').click()
  app.result.assertions.push(
    `Settings → Usage shows Cost, Tokens and Limits; Limits holds the Codex card (Session 58% left); the history read settled ${
      cost.empty ? 'on an empty period' : `at ${cost.total}`
    }${cost.sources.length ? ` with source states ${cost.sources.join(', ')}` : ''}; 7 days and Refresh read again.`
  )
}
