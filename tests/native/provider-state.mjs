import assert from 'node:assert/strict'
import { mkdir, rename, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { showModelList, until } from './codex-app.mjs'
import { inspect, passiveStartup } from './durable-history.mjs'
import { closeProviders, openProviders } from './provider-profiles.mjs'

/** Real UI/IPC/engine; only the external Codex peer controls check outcomes. */
export async function providerState(app) {
  const { browser } = app
  const row = () => browser.$('[data-provider-instance="default"]')
  const checkAgain = () => browser.$('section[aria-label="Providers"] header').$('button=Check all')
  const state = (value) =>
    until(async () => (await row().getAttribute('data-provider-status')) === value, `provider ${value}`)
  const settings = () => openProviders(app)
  const close = () => closeProviders(app)
  await until(
    async () => (await browser.$('[data-slot="provider-setup"]').getText()).includes('Checking Codex'),
    'automatic launch check'
  )
  assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
  assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
  await settings()
  await state('checking')
  assert.equal(await browser.$('button=Add provider').isExisting(), true)
  assert.equal(await row().$('button[aria-label^="Actions for "]').isExisting(), true)
  assert.equal(await checkAgain().isEnabled(), false)
  await app.appearance('settings-checking')
  await rm(join(app.control, 'hold-models'))
  await state('ready')
  await passiveStartup(app, [])
  assert.match(await row().getText(), /Ready/)
  assert.equal(await row().$('span=0.167.0').isDisplayed(), true)
  assert.doesNotMatch(await row().getText(), /codex-cli /)
  await app.appearance('settings-ready')
  await close()
  await app.setup()
  await browser.$('textarea[aria-label="Message"]').setValue('Keep this draft through a failed refresh')
  await settings()

  await app.gate('handshake-failure')
  await checkAgain().click()
  await state('failed')
  const stale = row().$('summary*=Last known models')
  assert.match(await stale.getText(), /Refresh required/)
  const models = row().$('details > p')
  assert.equal(await browser.execute((el) => el.closest('details').open, await models), false)
  await stale.click()
  assert.ok(await browser.execute((el) => el.closest('details').open, await models))
  assert.match(await models.getText(), /Scripted Codex model/)
  assert.match(await row().getText(), /scripted handshake failed/)
  await app.appearance('settings-failed-refresh')
  await close()
  assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
  assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
  assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft through a failed refresh')
  assert.match(await browser.$('[data-slot="provider-setup"]').getText(), /scripted handshake failed/)
  await app.appearance('launch-failed-refresh')
  await settings()
  await rm(join(app.control, 'handshake-failure'))
  await checkAgain().click()
  await state('ready')
  await close()
  const folder = join(app.workspace, 'fixture-project')
  const hidden = `${folder}-hidden`
  await mkdir(folder)
  await app.seedProject(folder)
  await rename(folder, hidden)
  try {
    await app.chooseProject('fixture-project')
    await until(
      async () =>
        (await browser.$('[data-slot="provider-setup"]').getText()).includes('Choose an existing workspace directory'),
      'invalid workspace refused'
    )
    await settings()
    await app.gate('older-version')
    await checkAgain().click()
    await state('unsupported')
    assert.match(await row().getText(), /Install Codex 0\.167\.0 or newer/)
    await app.appearance('settings-older-version')
    const resize = async (width, height) => {
      await browser.setWindowSize(width, height)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(width * 2 - inner.width, height * 2 - inner.height)
    }
    await resize(760, 850)
    await app.appearance('settings-narrow')
    await resize(1280, 850)
    await close()
    assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
    assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
    assert.match(await browser.$('[data-slot="provider-setup"]').getText(), /Choose an existing workspace directory/)
  } finally {
    await rename(hidden, folder)
  }
  await settings()
  await rm(join(app.control, 'older-version'))
  await app.gate('newer-version')
  await checkAgain().click()
  await state('ready')
  assert.match(await row().getText(), /Ready/)
  assert.equal(await row().$('span=0.168.0').isDisplayed(), true)
  assert.doesNotMatch(await row().getText(), /codex-cli /)
  assert.doesNotMatch(await row().getText(), /0\.166\.0|Unsupported version/)
  const beforeWork = await app.records()
  assert.equal(
    beforeWork.some((entry) => entry.direction === 'out' && /^(thread|turn)\//.test(entry.message?.method ?? '')),
    false
  )
  await close()
  await app.gate('extended-model-catalog')
  await app.chooseProject('fixture-project')
  await app.setup()
  assert.equal(await browser.$('[data-slot="provider-version-notice"]').isExisting(), false)
  await until(
    async () =>
      (await browser.$('button[aria-label="Model and options, Codex"]').getText()).includes('Scripted Codex model'),
    'the refreshed catalog selects its default model'
  )
  await app.send('Use the automatically checked default provider')
  await app.partial()
  await app.gate('continue')
  await app.terminal('completed')
  const modelPicker = browser.$('button[aria-label="Model and options, Codex"]')
  await modelPicker.click()
  const search = await showModelList(browser)
  await search.setValue('Alternate')
  await browser.$('[role="option"]*=Alternate').click()
  await browser.$('[role="slider"][aria-label="Effort"]').waitForDisplayed()
  await until(
    () => inspect(app).history.sessions[0]?.nextModelSelection?.model === 'alternate',
    'saved Session selects the next model on the newer provider version'
  )
  await browser.keys('Escape')
  app.result.assertions.push(
    'Automatic check, stale catalog on failed refresh, retry, and supported/older-version states in compact Providers settings. Invalid workspace stays refused. The newer release clears the warning and can start with its reported model. No work begins before Send. The saved Session can choose its next model on the newer release.'
  )
}
