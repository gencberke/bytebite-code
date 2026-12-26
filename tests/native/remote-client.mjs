// The second, isolated desktop signs in through New session. All commands are
// fixed UI interactions. The private file driver never supplies script or selectors.
import assert from 'node:assert/strict'
import { until, waitForPopoverControl } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'

const dialog = '[data-slot="dialog-content"][data-state="open"]'
const local = 'button[aria-label="Environment, This computer"]'
const picker = 'button[aria-label^="Environment, "]'
const menu = '[aria-label="Choose environment"]'

async function showMenu(browser, selector) {
  const trigger = browser.$(selector)
  await trigger.waitForEnabled({ timeout: 30000 })
  await trigger.click()
  await waitForPopoverControl(browser, browser.$(menu))
}

async function pairDialog(browser) {
  await showMenu(browser, local)
  await browser.$(menu).$('button=Pair a computer…').click()
  await waitForPopoverControl(browser, browser.$(dialog))
}

export async function enrollClient(app, config) {
  const { browser } = app
  await pairDialog(browser)
  const form = browser.$(dialog).$('form:has(input[name="password"])')
  for (const field of ['origin', 'label', 'username', 'password'])
    await form.$(`input[name="${field}"]`).setValue(config[field])
  await form.$('button=Sign in').click()
  await browser.$(dialog).$('button=Request pairing').waitForEnabled({ timeout: 45000 })
  return { label: config.label, origin: config.origin }
}

async function redeem(browser, { code, scopes }, permissions) {
  assert.ok(typeof code === 'string' && /^[A-Za-z0-9 -]{12,32}$/.test(code))
  assert.ok(Array.isArray(scopes) && scopes.includes('read') && scopes.every((s) => Object.hasOwn(permissions, s)))
  const form = browser.$(dialog).$('form:has(input[name="code"])')
  await form.$('input[name="code"]').setValue(code)
  const seen = new Set()
  for (const label of await form.$$('fieldset label')) {
    const text = await label.getText()
    const right = Object.keys(permissions).find((key) => permissions[key] === text.trim())
    assert.ok(right && !seen.has(right))
    seen.add(right)
    const box = label.$('[role="checkbox"]')
    const enabled = String(scopes.includes(right))
    if ((await box.getAttribute('aria-checked')) !== enabled) await box.click()
    assert.ok((await box.getAttribute('aria-checked')) === enabled)
  }
  assert.ok(seen.size === Object.keys(permissions).length)
  await form.$('button=Request pairing').click()
  await browser.$(dialog).$('code[aria-label="Comparison digits"]').waitForExist({ timeout: 30000 })
}

async function openComputer(app) {
  const { browser } = app
  const open = browser.$(dialog).$('button=Open computer')
  await open.waitForEnabled({ timeout: 45000 })
  await open.click()
  await browser.$(dialog).waitForExist({ reverse: true })
  await browser.$('[data-session-row-id] [role="button"]').waitForDisplayed({ timeout: 30000 })
  await browser.$(picker).waitForEnabled({ timeout: 30000 })
  assert.ok(!(await browser.$(local).isExisting()))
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
  if (!(await browser.$(local).isExisting())) {
    await app.newSession()
    await showMenu(browser, picker)
    await browser.$(menu).$('bdi=This computer').click()
  }
  await browser.$(local).waitForEnabled({ timeout: 30000 })
  await browser.$('[data-session-row-id]').waitForExist({ reverse: true })
  assert.ok(inspect(app).history.sessions.length === 0)
  return { local: true }
}

export async function signOutClient(app, settings) {
  const { browser } = app
  if (!(await browser.$(dialog).isExisting())) {
    await returnLocal(app)
    await pairDialog(browser)
  }
  const form = browser.$(dialog)
  if (await form.$('button=Sign out').isExisting()) {
    await form.$('button=Sign out').click()
    await form.$('button=Confirm sign out').click()
    await until(
      async () => !(await browser.$(dialog).isExisting()) || (await form.$('input[name="password"]').isExisting()),
      'client signed out'
    )
  }
  if (await browser.$(dialog).isExisting()) await form.$('button[aria-label="Close"]').click()
  await browser.$('[data-slot="dialog-overlay"]').waitForExist({ reverse: true })
  await settings(browser)
  await until(
    async () => (await browser.$('section[aria-label="This computer"]').getText()).includes('Off'),
    'incoming access stayed off'
  )
}

export async function operateClient(app, request, permissions) {
  switch (request.action) {
    case 'redeem':
      return redeem(app.browser, request, permissions)
    case 'digits': {
      const digits = (await app.browser.$(dialog).$('code[aria-label="Comparison digits"]').getText()).replace(
        /\s/g,
        ''
      )
      assert.ok(/^\d{8}$/.test(digits))
      return { digits }
    }
    case 'openComputer':
      return openComputer(app)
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
