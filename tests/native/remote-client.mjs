// The second, isolated desktop signs in through New session. All commands are
// fixed UI interactions. The private file driver never supplies script or selectors.
import assert from 'node:assert/strict'
import { until, waitForPopoverControl } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

const dialog = '[data-slot="dialog-content"][data-state="open"]'
// Signing in gives this computer the name its owner chose.
let ownName = 'This computer'
const local = () => `button[aria-label="Environment, ${ownName}"]`
const picker = 'button[aria-label^="Environment, "]'
const menu = '[aria-label="Choose environment"]'

async function showMenu(browser, selector) {
  const trigger = browser.$(selector)
  await trigger.waitForEnabled({ timeout: 30000 })
  await trigger.click()
  await waitForPopoverControl(browser, browser.$(menu))
}

async function devicesDialog(browser) {
  await showMenu(browser, local())
  await browser.$(menu).$('button=Devices…').click()
  await waitForPopoverControl(browser, browser.$(dialog))
}

export async function nameComputer(browser, setup, label, accept) {
  const name = setup.$('input[name="name"]')
  await name.waitForExist({ timeout: 45000 })
  await name.setValue(label)
  const access = setup.$('button[role="switch"]')
  if ((await access.getAttribute('aria-checked')) !== String(accept)) await access.click()
  await setup.$('button=Continue').click()
  // "Do this later" becomes "Done" once another device is listed.
  const finish = () => setup.$('//button[normalize-space()="Done" or normalize-space()="Do this later"]')
  await until(async () => (await finish().isExisting()) && (await finish().isEnabled()), 'last setup step')
  await finish().click()
  const own = browser.$('section[aria-label="This computer"]')
  await until(async () => (await own.isExisting()) && (await own.getText()).includes(label), 'computer named', 15000)
}

export async function enrollClient(app, config) {
  const { browser } = app
  await devicesDialog(browser)
  const form = browser.$(dialog).$('form:has(input[name="password"])')
  const change = form.$('button=Change server')
  if (await change.isExisting()) await change.click()
  for (const field of ['origin', 'username', 'password']) await form.$(`input[name="${field}"]`).setValue(config[field])
  await form.$('button=Sign in').click()
  // It accepts connections too, so the phone can hold two computers at once.
  await nameComputer(browser, browser.$(dialog), config.label, true)
  ownName = config.label
  return { label: config.label, origin: config.origin }
}

const row = (browser, computer) => {
  assert.ok(typeof computer === 'string' && /^[\w -]+$/.test(computer))
  return browser.$(dialog).$(`[role="group"][aria-label="${computer}"]`)
}

async function connect(browser, { computer }) {
  const other = row(browser, computer)
  await other.$('button=Connect').waitForEnabled({ timeout: 45000 })
  await other.$('button=Connect').click()
  await other.$('[data-slot="comparison-digits"]').waitForExist({ timeout: 30000 })
}

async function openComputer(app, { computer }) {
  const { browser } = app
  const open = row(browser, computer).$('button=Open')
  await open.waitForEnabled({ timeout: 45000 })
  await open.click()
  await browser.$(dialog).waitForExist({ reverse: true })
  await browser.$('[data-session-row-id] [role="button"]').waitForDisplayed({ timeout: 30000 })
  await browser.$(picker).waitForEnabled({ timeout: 30000 })
  assert.ok(!(await browser.$(local()).isExisting()))
  assert.ok((await browser.getUrl()).split('#')[0] === app.result.origin.split('#')[0])
  assert.ok(inspect(app).history.sessions.length === 0)
  return { opened: true }
}

async function send(app, { title, text }) {
  assert.ok(typeof title === 'string' && title.trim() && typeof text === 'string' && text.trim())
  const { browser } = app
  const session = await until(async () => {
    const matching = []
    for (const row of await browser.$$('[data-session-row-id]')) {
      if ((await row.$('[role="button"]').getAttribute('aria-label')) === title)
        matching.push(await row.getAttribute('data-session-row-id'))
    }
    return matching.length === 1 && matching[0]
  }, 'one remote session with the requested title')
  assert.ok(/^[A-Za-z0-9_-]+$/.test(session))
  await app.selectSession(session, { expand: false })
  const matchingMessage = () =>
    browser.execute(
      (session, text) => {
        const matches = [...document.querySelectorAll('[data-turn-status]')].filter(
          (node) =>
            node.dataset.sessionId === session &&
            [...node.querySelectorAll('[data-slot="user-message"] p')].some((body) => body.textContent.trim() === text)
        )
        return matches.map((node) => node.dataset.turnId)
      },
      session,
      text
    )
  assert.ok((await matchingMessage()).length === 0)
  const input = browser.$('textarea[aria-label="Message"]')
  await until(
    async () => (await input.isEnabled()) && !(await input.getProperty('readOnly')),
    'writable remote composer'
  )
  await input.setValue(text)
  const send = browser.$('button[aria-label="Send"]')
  await send.waitForEnabled()
  await send.click()
  const turn = await until(
    async () => {
      const messages = await matchingMessage()
      return messages.length === 1 && messages[0]
    },
    'follow-up rendered in the client Session',
    45000
  )
  assert.ok(inspect(app).history.sessions.length === 0)
  return { session, turn }
}

async function returnLocal(app) {
  const { browser } = app
  if (!(await browser.$(local()).isExisting())) {
    await app.newSession()
    await showMenu(browser, picker)
    await browser
      .$(menu)
      .$('bdi=' + ownName)
      .click()
  }
  await browser.$(local()).waitForEnabled({ timeout: 30000 })
  // The other computer's Sessions stay in the one list.
  await browser.$('[data-session-row-id]').waitForExist()
  assert.ok(inspect(app).history.sessions.length === 0)
  return { local: true }
}

export async function signOutClient(app, settings) {
  const { browser } = app
  if (!(await browser.$(dialog).isExisting())) {
    await returnLocal(app)
    await devicesDialog(browser)
  }
  const form = browser.$(dialog)
  if (await form.$('button=Sign out…').isExisting()) {
    await form.$('button=Sign out…').click()
    await form.$('button=Sign out').click()
    await until(() => form.$('input[name="password"]').isExisting(), 'client signed out')
    ownName = 'This computer'
  }
  await form.$('button[aria-label="Close"]').click()
  await browser.$('[data-slot="dialog-overlay"]').waitForExist({ reverse: true })
  await settings(browser)
  await until(
    () => browser.$('section[aria-label="Set up remote access"] input[name="password"]').isExisting(),
    'no sign-in left'
  )
}

async function approve(browser, { label, digits }) {
  const request = browser.$(dialog)
  await until(
    async () => (await request.isExisting()) && (await request.$('[data-slot="dialog-title"] bdi').isExisting()),
    'incoming request',
    45000
  )
  assert.equal(await request.$('[data-slot="dialog-title"] bdi').getText(), label)
  assert.equal((await request.$('[data-slot="comparison-digits"]').getText()).replace(/\s/g, ''), digits)
  await request.$('button=Numbers match, allow').click()
  await request.waitForExist({ reverse: true, timeout: 30000 })
}

export async function operateClient(app, request) {
  switch (request.action) {
    case 'connect':
      return connect(app.browser, request)
    case 'digits': {
      const digits = (await app.browser.$(dialog).$('[data-slot="comparison-digits"]').getText()).replace(/\s/g, '')
      assert.ok(/^\d{8}$/.test(digits))
      return { digits }
    }
    case 'approve':
      return approve(app.browser, request)
    case 'openComputer':
      return openComputer(app, request)
    case 'send':
      return send(app, request)
    case 'local':
      return returnLocal(app)
    case 'close':
      return
    default:
      throw new Error('Unexpected remote client command')
  }
}
