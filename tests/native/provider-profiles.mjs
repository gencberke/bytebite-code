import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { chooseHarness, until } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

/** A dialog over Settings; Settings is itself a dialog window (GEN-199). */
export const overSettings = '//*[@role="dialog"][not(.//aside[@aria-label="Settings pages"])]'
export const dialog = (app) => app.browser.$(overSettings)
export async function openProviders(app) {
  const { browser } = app
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Providers').click()
  await browser.$('h1=Providers').waitForDisplayed()
}
export async function closeProviders(app) {
  const { browser } = app
  await browser.$('button[aria-label="Close settings"]').click()
  await until(
    () => browser.execute(() => document.activeElement?.matches('button[aria-label="Settings"]')),
    'Settings trigger regains focus'
  )
}

export const providerRow = (app, name, status) =>
  until(
    async () => {
      for (const row of await app.browser.$$('[data-provider-instance]')) {
        if (
          (await row.getText()).includes(name) &&
          (!status || (await row.getAttribute('data-provider-status')) === status)
        )
          return row
      }
    },
    `${name} ${status ?? 'profile'} row`
  )

async function finishAccountDialog(app, editor) {
  await until(async () => {
    if (!(await editor.isExisting())) return true
    const close = editor.$('button=Done')
    if (await close.isExisting()) {
      await close.click()
      return false
    }
    const later = editor.$('button=Finish later')
    if (await later.isExisting()) {
      const cancel = editor.$('button=Cancel sign-in')
      if (await cancel.isExisting()) await cancel.click()
      await later.click()
      return false
    }
    return false
  }, 'account dialog closed')
}

/** Opens Add provider and picks one: a removed provider's Add, or another account of a listed one. */
async function pickProvider(app, provider) {
  await app.browser.$('button=Add provider').click()
  const editor = dialog(app)
  await editor.waitForDisplayed()
  await editor.$('ul[aria-label="Providers to add"]').$(`button*=${provider}`).click()
  return editor
}

export async function addProfile(app, { name, home, provider = 'Codex' }) {
  const editor = await pickProvider(app, provider)
  await editor.$('[aria-label="Account name"]').setValue(name)
  await editor.$('summary=Advanced').click()
  await editor.$('[aria-label="Configuration directory"]').setValue(home)
  await editor.$('button[type="submit"]').click()
  await finishAccountDialog(app, editor)
}

export async function openMenu(browser, selector) {
  await browser.$(selector).waitForEnabled()
  // Resolve the trigger in the webview: this driver does not deserialize remote elements.
  const focused = await browser.execute((selector) => {
    const trigger = document.querySelector(selector)
    if (!(trigger instanceof HTMLButtonElement) || trigger.disabled) return false
    trigger.focus()
    return document.activeElement === trigger
  }, selector)
  assert.ok(focused, `Could not focus menu trigger ${selector}`)
  await browser.keys('ArrowDown')
  await browser.$('[role="menu"]').waitForDisplayed()
}

async function rowAction(app, name, action) {
  const row = await providerRow(app, name)
  const binding = await row.getAttribute('data-provider-instance')
  assert.ok(binding, `Missing provider binding for ${name}`)
  await openMenu(app.browser, `[data-provider-instance=${JSON.stringify(binding)}] button[aria-label^="Actions for "]`)
  await app.browser.$(`[role="menuitem"]=${action}…`).click()
  await dialog(app).waitForDisplayed()
}

export async function chooseProvider(app, name) {
  await chooseHarness(app.browser, name)
}

async function chooseProfile(app, name) {
  const { browser } = app
  await chooseProvider(app, name)
  await until(
    async () => !(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'ready to send with named profile'
  )
}

export async function providerProfiles(app, capture) {
  const home = join(app.output, 'provider-work')
  await mkdir(home, { recursive: true })
  await openProviders(app)
  let editor = await pickProvider(app, 'Codex')
  await editor.$('[aria-label="Account name"]').waitForDisplayed()
  await capture('profile-add')
  await editor.$('[aria-label="Account name"]').setValue('Work')
  await editor.$('summary=Advanced').click()
  await editor.$('[aria-label="Configuration directory"]').setValue('relative')
  await editor.$('button[type="submit"]').click()
  await editor.$('[role="alert"]').waitForDisplayed()
  assert.match(await editor.$('[role="alert"]').getText(), /absolute provider configuration directory/)
  assert.equal(await editor.$('[aria-label="Account name"]').getValue(), 'Work')
  assert.equal(await editor.$('[aria-label="Configuration directory"]').getValue(), 'relative')
  await capture('profile-save-error')
  await editor.$('[aria-label="Configuration directory"]').setValue(home)
  await editor.$('button[type="submit"]').click()
  await finishAccountDialog(app, editor)
  const binding = await (await providerRow(app, 'Work', 'ready')).getAttribute('data-provider-instance')
  assert.notEqual(binding, 'default')
  await closeProviders(app)

  await chooseProfile(app, 'Work')
  await app.send('Use this named provider binding')
  await app.gate('continue')
  await app.terminal('completed', { expand: false })
  const { session: id } = await app.identity()
  assert.equal(inspect(app).history.sessions.find((session) => session.id === id).providerInstance, binding)

  await openProviders(app)
  await rowAction(app, 'Work', 'Edit')
  editor = dialog(app)
  await editor.waitForDisplayed()
  assert.equal(await editor.$('[aria-label="Account provider"]').isEnabled(), false)
  assert.equal(await editor.$('[aria-label="Configuration directory"]').isEnabled(), false)
  assert.equal(await editor.$('[aria-label="Provider executable path"]').isEnabled(), true)
  assert.equal(await editor.$('[aria-label="Provider executable path"]').getValue(), '')
  await capture('profile-edit-bound')
  await editor.$('[aria-label="Account name"]').setValue('Work renamed')
  await editor.$('button=Save').click()
  await editor.waitForExist({ reverse: true })
  assert.equal(await (await providerRow(app, 'Work renamed', 'ready')).getAttribute('data-provider-instance'), binding)
  await closeProviders(app)
  await app.close()
  await app.open()
  await openProviders(app)
  assert.equal(await (await providerRow(app, 'Work renamed', 'ready')).getAttribute('data-provider-instance'), binding)
  await rowAction(app, 'Work renamed', 'Remove')
  await capture('profile-remove')
  const removeDialog = dialog(app)
  await removeDialog.$('button=Remove').click()
  await removeDialog.waitForExist({ reverse: true })
  await app.browser.$(`[data-provider-instance="${binding}"]`).waitForExist({ reverse: true })
  await closeProviders(app)
  await app.selectSession(id)
  assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
  assert.match(
    await app.browser.$('textarea[aria-label="Message"]').getAttribute('placeholder'),
    /original provider profile was removed/i
  )
  assert.equal((await app.identity()).session, id)
  await removeAndRestoreBuiltIn(app, capture)
  app.result.assertions.push(
    'A named profile is validated, checked, selected, and bound to a real Session. Same-binding edits and relaunch retain its identity. Removal clears its row and leaves bound history readable with a continuation explanation.',
    'The built-in Codex is removed while a saved Session uses it. Its row stays away after a relaunch and the Session says how to continue. Adding it back shows it ready, and the same Session runs another Turn on the same binding.'
  )
}

/** Removing a provider the app comes with keeps its binding, so adding it back continues its Sessions (GEN-352). */
async function removeAndRestoreBuiltIn(app, capture) {
  const codex = '[data-provider-instance="default"]'
  const composer = () => app.browser.$('textarea[aria-label="Message"]')
  await app.newSession()
  await app.setup()
  await app.send('Use the built-in provider')
  await app.gate('continue')
  await app.terminal('completed', { expand: false })
  const { session: id } = await app.identity()

  await openProviders(app)
  await rowAction(app, 'Codex', 'Remove')
  assert.match(await dialog(app).getText(), /1 session/)
  await capture('provider-remove')
  await dialog(app).$('button=Remove').click()
  await app.browser.$(codex).waitForExist({ reverse: true })
  await until(
    () => app.browser.execute(() => document.activeElement?.textContent?.includes('Add provider')),
    'focus moves to Add provider'
  )
  await closeProviders(app)
  await app.close()
  await app.open()
  await openProviders(app)
  assert.equal(await app.browser.$(codex).isExisting(), false)
  await closeProviders(app)
  await app.selectSession(id)
  assert.equal(await composer().getProperty('readOnly'), true)
  assert.match(await composer().getAttribute('placeholder'), /Add it back in Settings/)
  assert.doesNotMatch(
    await app.browser.$(`[data-session-row-id="${id}"]`).getText(),
    /Error/,
    'removing a provider does not mark its Session as failed'
  )

  await openProviders(app)
  const editor = await pickProvider(app, 'Codex')
  await editor.$('h2=Codex is ready').waitForDisplayed()
  await capture('provider-restored')
  await editor.$('button=Done').click()
  await editor.waitForExist({ reverse: true })
  await app.browser.$(`${codex}[data-provider-status="ready"]`).waitForExist()
  await closeProviders(app)
  await until(async () => !(await composer().getProperty('readOnly')), 'the restored provider continues its Session')
  await app.send('Continue after adding the provider back')
  await until(
    () => inspect(app).history.sessions.find((session) => session.id === id)?.turns?.length === 2,
    'a second Turn on the same Session'
  )
  await app.terminal('completed', { expand: false })
  assert.equal((await app.identity()).session, id)
  assert.equal(inspect(app).history.sessions.find((session) => session.id === id).providerInstance, 'default')
}
