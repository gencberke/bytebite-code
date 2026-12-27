// The second, isolated desktop signs in through New session. All commands are
// fixed UI interactions. The private file driver never supplies script or selectors.
import assert from 'node:assert/strict'
import { join } from 'node:path'
import { chooseMode } from './work-modes.mjs'
import { jsonLines, modelPickerSelector, showModelList, until, waitForPopoverControl } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'
import { chooseScene } from './steps/settings-steps.mjs'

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

async function openSession(app, title) {
  assert.ok(typeof title === 'string' && title.trim())
  const { browser } = app
  const item = await until(async () => {
    const matching = []
    for (const row of await browser.$$('[data-session-row-id]')) {
      if ((await row.$('[role="button"]').getAttribute('aria-label')) === title) matching.push(row)
    }
    return matching.length === 1 && matching[0]
  }, 'one remote session with the requested title')
  // Only the active computer uses a bare row id. Another computer's
  // prefix can contain arbitrary display characters and is never a selector.
  const session = (await item.getAttribute('data-session-row-id')).split('/').at(-1)
  assert.ok(/^[A-Za-z0-9_-]+$/.test(session))
  await item.$('[role="button"]').click()
  await browser.$(`[data-session-id="${session}"][data-turn-status]`).waitForDisplayed()
  return session
}

async function writableComposer(browser) {
  const input = browser.$('textarea[aria-label="Message"]')
  await until(
    async () => (await input.isEnabled()) && !(await input.getProperty('readOnly')),
    'writable remote composer'
  )
  return input
}

async function showSessionScene(browser) {
  await browser.$('button[aria-label="Settings"]').click()
  try {
    const nav = browser.$('aside[aria-label="Settings pages"]')
    await nav.waitForExist()
    if (await nav.isDisplayed()) await nav.$('button=Scene').click()
    else await browser.$('select[aria-label^="Settings page"]').selectByAttribute('value', 'scene')
    await chooseScene(browser, 'Orbit')
    const show = browser.$('button[aria-label="Show in sessions"]')
    if ((await show.getAttribute('aria-checked')) !== 'true') await show.click()
    await browser.$('[data-slot="settings-save-status"][data-save-status="saved"]').waitForExist()
  } finally {
    await browser.$('button[aria-label="Close settings"]').click()
  }
  await browser.$('[data-slot="settings-page"]').waitForExist({ reverse: true })
}

async function sharedWindow(app, { title, computer }) {
  const { browser } = app
  const session = await openSession(app, title)
  const draft = 'Keep this draft on the remote session.'
  const message = await writableComposer(browser)
  await message.setValue(draft)
  await showSessionScene(browser)
  const scene = 'canvas[data-slot="scene-backdrop"]'
  await browser.$(scene).waitForDisplayed()
  await browser.$('button=Extensions').click()
  await browser.$('[data-slot="extensions"]').waitForDisplayed()
  await browser.$('button[aria-label="Refresh local extensions"]').waitForEnabled()
  await app.capture('remote-extensions')
  await browser.$('button[aria-label="Back"]').click()
  await browser.$('textarea[aria-label="Message"]').waitForDisplayed()
  await browser.$('nav[aria-label="Sidebar"]').$('button*=Dashboard').click()
  const entry = browser.$('[data-slot="dashboard"] [aria-label="Session list"] button')
  await entry.waitForDisplayed()
  assert.ok((await entry.getText()).includes(title))
  assert.equal(await entry.$('[data-slot="dashboard-device"]').getText(), computer)
  await app.capture('remote-dashboard')
  await entry.click()
  await browser.$(`[data-session-id="${session}"][data-turn-status]`).waitForDisplayed()
  const reopened = await writableComposer(browser)
  assert.equal(await reopened.getValue(), draft)

  await returnLocal(app)
  await browser.$('button[aria-label="Archived"]').click()
  const tray = browser.$('section[aria-label="Archived sessions"]')
  for (const name of [ownName, computer]) {
    assert.ok(/^[\w -]+$/.test(name))
    await tray.$(`section[aria-label="${name}"]`).$('p=No archived sessions.').waitForDisplayed()
  }
  await browser.$('button[aria-label="Archived"]').click()
  assert.equal(await openSession(app, title), session)
  await browser.$(scene).waitForDisplayed()
  const input = await writableComposer(browser)
  assert.equal(await input.getValue(), draft)
  await browser.$('button[aria-label="Attach file"]').waitForDisplayed()
  await browser.$('button[aria-label^="Permissions: "]').waitForDisplayed()
  await app.capture('remote-session-scene')
  await input.clearValue()
}

function remoteRow(session) {
  assert.ok(/^[A-Za-z0-9_-]+$/.test(session))
  return '[data-session-row-id$="/' + session + '"]'
}

async function organize(app, { session, computer }) {
  const { browser } = app
  await returnLocal(app)
  const target = remoteRow(session)
  const action = (label) => actionOnRow(browser, target, label)
  await action('Archive')
  await browser.$(target).waitForExist({ reverse: true, timeout: 30000 })
  const archived = browser.$('button[aria-label="Archived"]')
  await archived.click()
  assert.ok(/^[\w -]+$/.test(computer))
  const section = browser.$('section[aria-label="Archived sessions"] section[aria-label="' + computer + '"]')
  const restore = section.$('button[aria-label^="Restore "]')
  await restore.waitForExist({ timeout: 30000 })
  await app.capture('remote-archive')
  await restore.click()
  await browser.$(target).waitForExist({ timeout: 30000 })
  await archived.click()
  await action('Mark as unread')
  await browser.$(target + '[data-unread="true"]').waitForExist({ timeout: 30000 })
  assert.equal(inspect(app).history.sessions.length, 0)
}

async function actionOnRow(browser, target, label) {
  const trigger = browser.$(target + ' button[aria-label^="Session actions: "]')
  await trigger.waitForExist()
  await trigger.click()
  const actions = browser.$('[role="menu"][data-state="open"]')
  if (!(await actions.isExisting())) await browser.keys('ArrowDown')
  await actions.waitForDisplayed()
  await actions.$('[role="menuitem"]=' + label).click()
}

async function chooseAlternate(browser) {
  const picker = browser.$(modelPickerSelector)
  await until(async () => (await picker.getText()).includes('Scripted Codex model'), 'host catalog ready')
  await picker.click()
  await showModelList(browser)
  const option = browser.$('[role="option"]*=Alternate')
  await option.waitForDisplayed()
  await option.click()
  await browser.$('[role="slider"][aria-label="Effort"]').waitForDisplayed()
  await browser.keys('Escape')
  await until(async () => (await picker.getText()).includes('Alternate'), 'host model selected')
}

async function send(app, { title, text, alternate }) {
  assert.ok(typeof text === 'string' && text.trim())
  const { browser } = app
  const session = await openSession(app, title)
  if (alternate) await chooseAlternate(browser)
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
  const input = await writableComposer(browser)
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

async function forkOnComputer(app, { source, text }) {
  assert.match(source, /^[\w-]+$/)
  const { browser } = app
  const fork = browser.$('button[aria-label="Fork session"]')
  await fork.waitForEnabled({ timeout: 30000 })
  await fork.click()
  await browser.$('[data-slot="fork-marker"][data-direction="from"]').waitForDisplayed({ timeout: 30000 })
  // A fork inherits the original history without copying its rows into a second store.
  await browser.$(`[data-session-id="${source}"][data-turn-status="completed"]`).waitForExist()
  const field = await writableComposer(browser)
  await field.setValue(text)
  const send = browser.$('button[aria-label="Send"]')
  await send.waitForEnabled()
  await send.click()
  const branch = await until(
    () =>
      browser.execute(
        (source, text) => {
          const settled = [...document.querySelectorAll('[data-turn-status="completed"]')].filter(
            (node) =>
              node.dataset.sessionId !== source &&
              [...node.querySelectorAll('[data-slot="user-message"] p')].some(
                (body) => body.textContent.trim() === text
              )
          )
          return settled.length === 1 && settled[0].dataset.sessionId
        },
        source,
        text
      ),
    'first message settled in the remote fork',
    45000
  )
  assert.match(branch, /^[\w-]+$/)
  assert.notEqual(branch, source)
  await until(async () => (await field.getValue()) === '', 'fork binding cleared the admitted draft')
  assert.equal(inspect(app).history.sessions.length, 0)
  await app.capture('remote-fork')
  await returnLocal(app)
  const target = remoteRow(branch)
  await actionOnRow(browser, target, 'Archive')
  await browser.$(target).waitForExist({ reverse: true, timeout: 30000 })
  return { branch }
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
  const localIds = inspect(app).history.sessions.map(({ id }) => id)
  assert.deepEqual(localIds, app.result.localChildParent ? [app.result.localChildParent] : [])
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
    case 'sharedWindow':
      return sharedWindow(app, request)
    case 'organize':
      return organize(app, request)
    case 'expectRead':
      await app.browser.$(remoteRow(request.session) + '[data-unread="false"]').waitForExist({ timeout: 30000 })
      return
    case 'send':
      return send(app, request)
    case 'fork':
      return forkOnComputer(app, request)
    case 'local':
      return returnLocal(app)
    case 'subagentRequest': {
      await returnLocal(app)
      await app.setup()
      await chooseMode(app, 'Auto')
      await app.send('Check the reader with two subagents.')
      assert.match(await app.approval(), /Ping: /)
      const { session } = await app.identity()
      assert.ok(session)
      app.result.localChildParent = session
      return { session }
    }
    case 'expectSubagents': {
      await app.terminal('completed', { expand: false })
      const answers = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'answer')
      assert.equal(answers.length, 1)
      assert.equal((await app.identity()).session, app.result.localChildParent)
      assert.match(await app.browser.$('[data-slot="child-work-group"]').getText(), /1 failed/)
      await app.capture('local-children-complete')
      return { session: app.result.localChildParent }
    }
    case 'close':
      return
    default:
      throw new Error('Unexpected remote client command')
  }
}
