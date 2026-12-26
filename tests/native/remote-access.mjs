// Explicit --codex --case remote-access only. A private driver exchanges ready.json,
// request-1.json, response-1.json, … by atomic rename. Nothing here runs a provider
// or an account against a user profile. Keep screenshots and driver logs private too.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomBytes, randomUUID } from 'node:crypto'
import { privateDirectory, privateFile } from '../remote/private-exchange.mjs'
import { mkdir, rename, rm, writeFile } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { enrollClient, operateClient, signOutClient } from './remote-client.mjs'
import { CodexApp, exists, until } from './codex-app.mjs'
import { inspect } from './durable-history.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'

const permissions = {
  read: 'Read projects, sessions, messages and changes',
  operate: 'Start new sessions, send messages and stop turns',
  respond: 'Answer questions and decide approvals',
  fileRead: 'Browse and download workspace files',
  fileWrite: 'Upload and replace workspace files',
  terminal: 'Run an interactive shell',
  import: 'Review and import provider sessions in existing projects'
}
const seed = 'Read fixture.txt and summarize this project.'
const group = (name) => `section[aria-label="${name}"]`
const credentials = '[data-slot="settings-content"] form:has(input[name="password"])'

async function publish(path, contents) {
  const temp = path + '.' + randomUUID()
  try {
    await writeFile(temp, Buffer.isBuffer(contents) ? contents : JSON.stringify(contents), { flag: 'wx', mode: 0o600 })
    await rename(temp, path)
  } finally {
    await rm(temp, { force: true })
  }
}

async function configuration() {
  const {
    BYTEBITE_REMOTE_TEST_DIR: dir,
    BYTEBITE_REMOTE_TEST_ORIGIN: origin,
    BYTEBITE_REMOTE_TEST_SECONDARY
  } = process.env
  if (
    !dir ||
    !isAbsolute(dir) ||
    !/^http:\/\/127\.0\.0\.1:[1-9][0-9]{0,4}$/.test(origin ?? '') ||
    Number(origin.split(':').at(-1)) > 65535
  )
    throw new Error('remote-access needs a private BYTEBITE_REMOTE_TEST_DIR and a loopback BYTEBITE_REMOTE_TEST_ORIGIN')
  if (
    process.env.BYTEBITE_CODE_TEST_DRIVER ||
    ['CLAUDE', 'ANTIGRAVITY', 'OPENCODE'].some(
      (name) => process.env['BYTEBITE_CODE_' + name + '_EXECUTABLE'] !== undefined
    )
  )
    throw new Error('remote-access requires only the scripted Codex fixture')
  await privateDirectory(dir)
  for (const name of ['ready.json', 'request-1.json', 'response-1.json', 'native'])
    assert.ok(!(await exists(join(dir, name))), 'Expected a fresh driver directory')
  const client = process.env.BYTEBITE_REMOTE_CLIENT_TEST === '1'
  const secondary = client || BYTEBITE_REMOTE_TEST_SECONDARY === '1'
  const account = secondary
    ? await privateFile(join(dir, 'account.json')).catch(() => {
        throw new Error('Expected a private account.json for the second desktop')
      })
    : {
        username: 'native-' + randomBytes(8).toString('hex'),
        password: randomBytes(24).toString('hex'),
        label: 'Native workstation'
      }
  const { username, password, label } = account
  assert.ok(
    typeof username === 'string' &&
      /^[a-zA-Z0-9_.-]{3,32}$/.test(username) &&
      typeof password === 'string' &&
      Buffer.byteLength(password) >= 12 &&
      Buffer.byteLength(password) <= 256 &&
      typeof label === 'string' &&
      label.trim() &&
      Buffer.byteLength(label) <= 64,
    'Invalid fixture account'
  )
  return { dir, origin, secondary, client, username, password, label }
}

async function projectSession(app) {
  const project = 'remote-workbench'
  const folder = join(app.workspace, project)
  await mkdir(folder)
  await writeFile(join(folder, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  commitWorkspaceBaseline(folder)
  await app.browser.$('[data-slot="headline-project"]').waitForExist({ timeout: 15000 })
  await app.seedProject(folder)
  await app.chooseProject(project)
  await app.setup()
  await app.send(seed)
  await app.gate('continue')
  await app.terminal('completed', { expand: false })
  const { session } = await app.identity()
  const saved = inspect(app).history.sessions.find((item) => item.id === session)
  assert.ok(saved?.providerConversationReference && saved.projectId && saved.turns.length === 1)
  assert.ok(saved.items.some((item) => item.kind === 'userMessage' && item.text === seed))
  return { project, projectId: saved.projectId, session, title: saved.title, prompt: seed, folder }
}

async function settings(browser) {
  if (!(await browser.$('[data-slot="settings-page"]').isExisting()))
    await browser.$('button[aria-label="Settings"]').click()
  const nav = browser.$('aside[aria-label="Settings pages"]')
  await nav.waitForExist()
  if (await nav.isDisplayed()) await nav.$('button=Remote access').click()
  else await browser.$('select[aria-label^="Settings page"]').selectByAttribute('value', 'remote')
  await browser.$('h1=Remote access').waitForExist()
}
async function online(browser) {
  await until(
    async () =>
      (await browser.$(group('This computer')).getText()).includes('Online') &&
      (await browser.$(group('Pair a device')).$('button').isEnabled()),
    'host online',
    45000
  )
}

async function enroll(browser, config) {
  await settings(browser)
  await browser.$(credentials).waitForExist()
  assert.ok((await browser.$(group('This computer')).getText()).includes('Off'))
  if (!config.secondary) await browser.$(credentials).$('button=Create account').click()
  for (const field of ['origin', 'label', 'username', 'password'])
    await browser.$(credentials).$(`input[name="${field}"]`).setValue(config[field])
  await browser.$(credentials).$('button[type="submit"]').click()
  let recoveryCode = null
  if (!config.secondary) {
    const recovery = browser.$(group('Save your recovery code'))
    await recovery.waitForExist({ timeout: 45000 })
    recoveryCode = await recovery.$('code').getText()
    assert.ok(/^[a-f0-9]{64}$/.test(recoveryCode))
    await recovery.$('button=I saved it').click()
    await recovery.waitForExist({ reverse: true })
  }
  await online(browser)
  const hostId = await browser.$(group('This computer')).$('span.select-text').getText()
  assert.ok(/^[a-f0-9]{64}$/.test(hostId))
  return { hostId, recoveryCode }
}

async function named(browser, title, label) {
  assert.ok(typeof label === 'string' && label.length)
  const selector = group(title) + (title === 'Pairing request' ? '' : ' > div > div:has(bdi)')
  const matches = []
  for (const item of await browser.$$(selector)) {
    if ((await item.$('bdi').getText()) === label) matches.push(item)
  }
  assert.ok(matches.length <= 1, 'Ambiguous client label')
  return matches[0]
}

async function pending(browser, label) {
  const row = await until(() => named(browser, 'Pairing request', label), 'pending device', 30000)
  const digits = await row.$('code').getText()
  assert.ok(/^\d{8}$/.test(digits))
  const clientId = await row.$('span.select-text').getText()
  const controls = new Map()
  for (const field of await row.$$('label')) {
    const text = await field.getText()
    const scope = Object.keys(permissions).find((key) => text.startsWith(permissions[key]))
    if (!scope) assert.ok(text.includes('same eight digits'))
    controls.set(scope ?? 'matches', field.$('[role="checkbox"]'))
  }
  const scopes = [...controls.keys()].filter((key) => key !== 'matches')
  assert.ok(scopes.includes('read') && !(await controls.get('read').isEnabled()))
  assert.ok(!(await row.$('button=Approve pairing').isEnabled()))
  return { row, controls, digits, scopes, clientId }
}

async function pairing(browser, request) {
  const { row, controls, digits, scopes, clientId } = await pending(browser, request.label)
  if (request.action === 'pending') {
    await row.scrollIntoView({ block: 'center' })
    return { digits, scopes, clientId }
  }
  assert.ok(digits === request.digits, 'Confirmation digits differ')
  const approve = request.action === 'approve'
  const chosen = approve ? (request.scopes ?? scopes) : []
  if (approve) {
    assert.ok(Array.isArray(chosen) && chosen.includes('read') && chosen.every((s) => scopes.includes(s)))
    for (const scope of scopes) {
      const box = controls.get(scope)
      if (!chosen.includes(scope)) await box.click()
      assert.ok((await box.getAttribute('aria-checked')) === String(chosen.includes(scope)))
    }
    await controls.get('matches').click()
  }
  await row.$(approve ? 'button=Approve pairing' : 'button=Deny').click()
  await until(async () => !(await named(browser, 'Pairing request', request.label)), 'decision settled')
  if (approve) {
    const device = await until(() => named(browser, 'Paired devices', request.label), 'approved device')
    const text = await device.getText()
    assert.ok(text.includes(clientId))
    for (const [scope, description] of Object.entries(permissions))
      assert.ok(text.includes(description) === chosen.includes(scope))
  }
  return { clientId, scopes: chosen }
}

async function expectPrompt(app, session, text) {
  assert.ok(typeof text === 'string' && text.trim() && text !== seed)
  const saved = await until(
    () => {
      const history = inspect(app).history.sessions.find((s) => s.id === session)
      const matching = history.items.filter((i) => i.kind === 'userMessage' && i.text === text)
      if (matching.length !== 1) return false
      return history.turns.find((t) => t.id === matching[0].turnId && t.status === 'completed')
    },
    'accepted follow-up in original history',
    30000
  )
  await app.browser.$('button[aria-label="Close settings"]').click()
  try {
    await app.selectSession(session, { expand: false })
    await until(
      () =>
        app.browser.execute(
          (session, turn, text) =>
            Array.from(document.querySelectorAll('[data-turn-status="completed"]')).some(
              (node) =>
                node.dataset.sessionId === session &&
                node.dataset.turnId === turn &&
                Array.from(node.querySelectorAll('[data-slot="user-message"]')).some((message) =>
                  Array.from(message.querySelectorAll('p')).some((body) => body.textContent.trim() === text)
                )
            ),
          session,
          saved.id,
          text
        ),
      'same follow-up rendered in the local Session'
    )
    await app.capture('accepted-follow-up')
  } finally {
    await settings(app.browser)
  }
  return { session, turn: saved.id }
}

async function disable(browser) {
  const host = browser.$(group('This computer'))
  const stop = host.$('button=Turn off remote access')
  if (await stop.isExisting()) await stop.click()
  await until(
    async () =>
      (await host.$('button=Turn on remote access').isEnabled()) &&
      !(await browser.$(group('Pair a device')).isExisting()),
    'incoming access off'
  )
}

async function operate(app, ready, request, number, dir) {
  const { browser } = app
  switch (request.action) {
    case 'invite':
    case 'getCode': {
      const section = browser.$(group('Pair a device'))
      const codeField = () => section.$('code[aria-label="Pairing code"]')
      const previous = (await codeField().isExisting()) ? await codeField().getText() : ''
      if (request.action === 'invite') {
        await section.$('button').waitForEnabled()
        await section.$('button').click()
      }
      const code = await until(async () => {
        if (!(await codeField().isExisting())) return false
        const value = await codeField().getText()
        return value && (request.action === 'getCode' || value !== previous) && value
      }, 'one-use pairing code')
      assert.ok(await section.$('svg').isExisting())
      await section.scrollIntoView({ block: 'center' })
      return {
        code,
        hostId: ready.hostId,
        url: ready.origin + '/#' + new URLSearchParams({ pair: code, host: ready.hostId })
      }
    }
    case 'pending':
    case 'approve':
    case 'deny':
      return pairing(browser, request)
    case 'revoke': {
      const device = await until(() => named(browser, 'Paired devices', request.label), 'device to revoke')
      await device.$('button=Revoke').click()
      await until(async () => !(await named(browser, 'Paired devices', request.label)), 'device removed')
      break
    }
    case 'suspend': {
      const device = await until(() => named(browser, 'Account devices', request.label), 'device to suspend')
      await device.$('button=Suspend').click()
      await device.$('button=Confirm suspend').click()
      await until(
        async () => (await (await named(browser, 'Account devices', request.label)).getText()).includes('Suspended'),
        'device suspended'
      )
      break
    }
    case 'activity': {
      const activity = []
      for (const item of await browser.$$(group('Remote activity') + ' > div > div:has(bdi)'))
        activity.push({
          label: await item.$('bdi').getText(),
          detail: await item.getText(),
          action: await item.$('button').getText()
        })
      if (activity.length) await browser.$(group('Remote activity')).scrollIntoView({ block: 'center' })
      return { activity }
    }
    case 'stopActivity': {
      const row = await until(() => named(browser, 'Remote activity', request.label), 'remote activity')
      await row.$('button').click()
      await until(async () => !(await named(browser, 'Remote activity', request.label)), 'activity stopped')
      break
    }
    case 'expectPrompt':
      return expectPrompt(app, ready.session, request.text)
    case 'expectNewSession': {
      const { session, text } = request
      assert.ok(typeof session === 'string' && session.length > 0 && session !== ready.session)
      const sessions = inspect(app).history.sessions
      const original = sessions.find((s) => s.id === ready.session)
      const added = sessions.filter((s) => s.items.some((i) => i.kind === 'userMessage' && i.text === text))
      assert.ok(original && added.length === 1 && added[0].id === session && added[0].projectId === original.projectId)
      return expectPrompt(app, session, text)
    }
    case 'screenshot': {
      const file = join(dir, 'screenshot-' + number + '.png')
      const png = Buffer.from(await browser.takeScreenshot(), 'base64')
      assert.ok(png.subarray(1, 4).toString() === 'PNG')
      await publish(file, png)
      return { file }
    }
    case 'disable':
      await disable(browser)
      break
    case 'resume':
      await browser.$(group('This computer')).$('button=Turn on remote access').click()
      await online(browser)
      break
    case 'close':
      await disable(browser)
      break
    default:
      throw new Error('Unexpected remote driver command')
  }
}

async function signOut(browser) {
  await settings(browser)
  // A failed enrollment assertion may have left the test account's recovery
  // notice open. It blocks sign-out until acknowledged.
  const host = browser.$(group('This computer'))
  const action = await until(async () => {
    const recovery = browser.$(group('Save your recovery code'))
    if (await recovery.isExisting()) {
      await recovery.$('button=I saved it').click()
      return false
    }
    if (await host.$('button=Confirm sign out').isExisting()) return 'confirm'
    const button = host.$('button=Sign out')
    if (await button.isExisting()) return (await button.isEnabled()) && 'sign out'
    const form = browser.$(credentials)
    return (await form.isExisting()) && (await form.$('button[type="submit"]').isEnabled()) && 'signed out'
  }, 'host ready to sign out')
  if (action === 'signed out') return
  if (action === 'sign out') await host.$('button=Sign out').click()
  await host.$('button=Confirm sign out').click()
  await browser.$(credentials).waitForExist({ timeout: 15000 })
}

// Report a source location to the driver without serializing WDIO command arguments.
function failureSite(error) {
  return error?.stack?.match(/remote-(?:access|client)\.mjs:(\d+:\d+)\)?(?:\n|$)/)?.[1]
}

async function drive(app, config) {
  const { dir, origin, label, username, password } = config
  let phase = 'create local Session'
  let closed = false
  const secrets = [join(dir, 'ready.json')]
  const leave = () => (config.client ? signOutClient(app, settings) : signOut(app.browser))
  try {
    let ready
    if (config.client) {
      phase = 'sign in outgoing desktop'
      ready = await enrollClient(app, config)
      app.result.assertions.push('Signed in through the local New session environment picker.')
    } else {
      const project = await projectSession(app)
      phase = 'enroll host'
      const enrollment = await enroll(app.browser, config)
      ready = { username, password, label, origin, ...project, ...enrollment }
      await app.capture('remote-online')
      app.result.assertions.push(
        'Scripted Codex Session saved in a local project. Incoming access was off before enrollment and is now online.'
      )
    }
    await publish(secrets[0], ready)
    for (let number = 1; ; number++) {
      phase = 'wait for request ' + number
      const path = join(dir, 'request-' + number + '.json')
      const response = join(dir, 'response-' + number + '.json')
      const deadline = Date.now() + 15 * 60 * 1000
      for (;;) {
        if (await exists(join(dir, 'stop'))) return
        if (await exists(path)) break
        if (Date.now() >= deadline) throw new Error()
        await delay(100)
      }
      phase = 'read request ' + number
      try {
        const request = await privateFile(path)
        if (request.code || request.digits) secrets.push(path)
        phase = 'execute request ' + number
        const result =
          config.client && request.action !== 'screenshot'
            ? await operateClient(app, request, permissions)
            : await operate(app, ready, request, number, dir)
        if (request.action === 'close') {
          phase = 'remove test sign-in'
          await leave()
          closed = true
        }
        if (result?.code || result?.digits) secrets.push(response)
        await publish(response, { ok: true, ...result })
        app.result.assertions.push('Verified remote action ' + request.action)
        if (closed) return
      } catch (error) {
        await publish(response, { ok: false, error: phase, at: failureSite(error) })
        throw error
      }
    }
  } catch (error) {
    // Never pass a WebDriver exception containing form values or a raw JSON parse error to the runner.
    await publish(join(dir, 'failed.json'), { error: phase, at: failureSite(error) }).catch(() => {})
    await app.capture('driver-failure').catch(() => {})
    throw new Error('Remote acceptance failed during ' + phase)
  } finally {
    if (!closed) await leave().catch(() => {})
    for (const path of secrets) await rm(path, { force: true })
  }
}

export async function runRemoteAcceptance({ service, binary, run }) {
  const config = await configuration()
  const root = join(config.dir, 'native')
  await mkdir(root, { mode: 0o700 })
  // CodexApp captures backend logs, screenshots and the full failure DOM. All of
  // those must stay outside the normal, shareable native acceptance artifacts.
  const app = new CodexApp(service, binary, root, 'remote-access', 'ordinary')
  app.port = config.secondary ? 4446 : 4445
  app.workspace = join(root, 'workspace')
  await mkdir(app.workspace)
  const home = join(root, 'home')
  await mkdir(home)
  if (process.platform === 'darwin') {
    // A fresh HOME has no default user keychain. Keep synthetic credentials
    // inside this driver's private directory, separate from the login keychain.
    const folder = join(home, 'Library', 'Keychains')
    await mkdir(folder, { recursive: true, mode: 0o700 })
    const keychain = join(folder, 'login.keychain-db')
    const options = { env: { HOME: home, TMPDIR: home }, encoding: 'utf8', timeout: 10000 }
    execFileSync('/usr/bin/security', ['create-keychain', '-p', '', keychain], options)
    const selected = execFileSync('/usr/bin/security', ['default-keychain', '-d', 'user'], options)
    assert.equal(selected.trim(), JSON.stringify(keychain), 'Expected a disposable default keychain')
  }
  app.environment = {
    HOME: home,
    XDG_CONFIG_HOME: join(home, '.config'),
    XDG_CACHE_HOME: join(home, '.cache'),
    XDG_DATA_HOME: join(home, '.local', 'share')
  }
  const logging = process.env.WDIO_LOG_LEVEL
  process.env.WDIO_LOG_LEVEL = 'silent'
  try {
    await app.run(() => drive(app, config))
  } finally {
    if (logging === undefined) delete process.env.WDIO_LOG_LEVEL
    else process.env.WDIO_LOG_LEVEL = logging
    const { id, status, assertions, processCleanup } = app.result
    await writeFile(join(run, 'results.json'), JSON.stringify([{ id, status, assertions, processCleanup }], null, 2))
  }
}
