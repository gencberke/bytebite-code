import assert from 'node:assert/strict'
import { rm } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { passiveStartup } from './durable-history.mjs'

/** Real UI/IPC/engine; only the external Codex peer controls check outcomes. */
export async function providerState(app) {
  const { browser } = app
  const row = () => browser.$('[data-provider-instance="default"]')
  // Check again leads the Providers group and checks every instance (the compact list, GEN-130).
  const checkAgain = () => browser.$('section[aria-label="Providers"] header').$('button*=Check')
  const state = (value) =>
    until(async () => (await row().getAttribute('data-provider-status')) === value, `provider ${value}`)
  const settings = async () => {
    await browser.$('button[aria-label="Settings"]').click()
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
  }
  const close = () => browser.$('button[aria-label="Close settings"]').click()
  await until(
    async () => (await browser.$('[data-slot="provider-setup"]').getText()).includes('Checking Codex'),
    'automatic launch check'
  )
  assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
  await settings()
  await state('checking')
  assert.equal(await browser.$('button=Add instance').isExisting(), false)
  assert.equal(await browser.$('button=Edit').isExisting(), false)
  assert.equal(await browser.$('button=Remove').isExisting(), false)
  assert.equal(await checkAgain().isEnabled(), false)
  await app.appearance('settings-checking')
  await rm(join(app.control, 'hold-models'))
  await state('ready')
  await passiveStartup(app, [])
  // The engine reports Codex's own version line today; the fixture shows the bare number.
  assert.match(await row().getText(), /Ready\s*(?:codex-cli )?0\.167\.0/)
  await app.appearance('settings-ready')
  await close()
  await app.setup()
  await browser.$('textarea[aria-label="Message"]').setValue('Keep this draft through a failed refresh')
  await settings()

  await app.gate('handshake-failure')
  await checkAgain().click()
  await state('failed')
  assert.match(await row().getText(), /Last known models \(refresh required\): Scripted Codex model/)
  assert.match(await row().getText(), /scripted handshake failed/)
  await app.appearance('settings-failed-refresh')
  await close()
  assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
  assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft through a failed refresh')
  assert.match(await browser.$('[data-slot="provider-setup"]').getText(), /scripted handshake failed/)
  await app.appearance('launch-failed-refresh')
  await settings()
  await rm(join(app.control, 'handshake-failure'))
  await checkAgain().click()
  await state('ready')
  await close()
  await app.connectionDetails()
  await browser.$('input[aria-label="Workspace path"]').setValue(join(app.workspace, 'missing-folder'))
  await app.checkCodex()
  await until(
    async () =>
      (await browser.$('[data-slot="provider-setup"]').getText()).includes('Choose an existing workspace directory'),
    'invalid workspace refused'
  )
  await settings()
  await app.gate('untested-version')
  await checkAgain().click()
  await state('untested')
  await app.appearance('settings-untested')
  await row().$('button=Use this version').click()
  await until(
    async () => (await row().getText()).includes('Version acknowledged for this app run'),
    'engine acknowledgement'
  )
  await app.appearance('settings-acknowledged')
  const resize = async (width, height) => {
    await browser.setWindowSize(width, height)
    const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
    await browser.setWindowSize(width * 2 - inner.width, height * 2 - inner.height)
  }
  await resize(760, 850)
  await app.appearance('settings-narrow')
  await resize(1280, 850)
  await close()
  assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
  assert.match(await browser.$('[data-slot="provider-setup"]').getText(), /Choose an existing workspace directory/)
  await settings()
  await rm(join(app.control, 'untested-version'))
  await checkAgain().click()
  await state('ready')
  assert.match(await row().getText(), /0\.167\.0/)
  assert.doesNotMatch(await row().getText(), /0\.166\.0|Untested version|Version acknowledged/)
  const beforeWork = await app.records()
  assert.equal(
    beforeWork.some((entry) => entry.direction === 'out' && /^(thread|turn)\//.test(entry.message?.method ?? '')),
    false
  )
  await close()
  await app.setup()
  await app.send('Use the automatically checked default provider')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  await browser.$('button[aria-label="Model and options, Codex"]').click()
  await until(
    async () => (await browser.$('[data-slot="popover-content"]').getText()).includes('Set when the session starts.'),
    'fixed Session option explanation'
  )
  assert.equal(await browser.$('input[placeholder="Search models"]').isExisting(), false)
  assert.equal(await browser.$('[role="slider"][aria-label="Effort"]').isExisting(), false)
  await browser.keys('Escape')
  app.result.assertions.push(
    'Automatic check, actual catalog/capabilities, failed refresh with stale display, retry and engine version acknowledgement through shared Settings; invalid workspace stays refused after acknowledgement and current version supersedes its old warning; no work before Send; fixed Session model options remain unavailable'
  )
}
