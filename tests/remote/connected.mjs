// Opt in only against the isolated --codex --case remote-access loopback fixtures.
// BYTEBITE_REMOTE_RUN contains primary/ and, with BYTEBITE_REMOTE_CLIENT=1,
// client/. Start the client driver once account.json is ready. Set CHROME_BIN.
// Screenshots, driver requests and accounts belong only in the private run root.
import assert from 'node:assert/strict'
import { randomBytes, randomUUID } from 'node:crypto'
import { constants } from 'node:fs'
import { lstat, mkdir, open, readdir, readFile, realpath, rename, rm, writeFile } from 'node:fs/promises'
import { isAbsolute, join, resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright-core'

const root = process.env.BYTEBITE_REMOTE_RUN
const native = process.env.BYTEBITE_REMOTE_CLIENT === '1'
const scopes = ['read', 'operate', 'respond', 'import', 'fileRead', 'fileWrite', 'terminal']
let stage = 'private run directory'
let browser
let host
let screens
const step = (label) => {
  stage = label
  console.log(label)
}

async function privateDirectory(dir) {
  const stat = await lstat(dir)
  assert.ok(
    stat.isDirectory() &&
      stat.uid === process.getuid() &&
      (stat.mode & 0o777) === 0o700 &&
      (await realpath(dir)) === resolve(dir)
  )
}

async function receive(path, timeout = 60000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    let file
    try {
      file = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
      const stat = await file.stat()
      assert.ok(
        stat.isFile() &&
          stat.uid === process.getuid() &&
          stat.nlink === 1 &&
          (stat.mode & 0o777) === 0o600 &&
          stat.size <= 65536
      )
      return JSON.parse(await file.readFile('utf8'))
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
    } finally {
      await file?.close()
    }
    await wait(100)
  }
  throw new Error('Driver timeout')
}
async function publish(path, data) {
  assert.ok(
    !(await lstat(path).catch((error) => {
      if (error.code !== 'ENOENT') throw error
      return null
    }))
  )
  const temp = path + '.' + randomUUID()
  try {
    await writeFile(temp, JSON.stringify(data), { mode: 0o600, flag: 'wx' })
    await rename(temp, path)
  } finally {
    await rm(temp, { force: true })
  }
}
async function driver(name) {
  const dir = join(root, name)
  await privateDirectory(dir)
  const ready = await receive(join(dir, 'ready.json'), 120000)
  assert.ok(!(await readdir(dir)).some((file) => /^(request|response)-[0-9]+\.json$/.test(file)))
  let number = 0
  async function call(action, params = {}) {
    const id = ++number
    const previous = stage
    stage = name + ' driver ' + action
    await publish(join(dir, 'request-' + id + '.json'), { action, ...params })
    const result = await receive(join(dir, 'response-' + id + '.json'))
    assert.ok(result.ok)
    stage = previous
    return result
  }
  return { ready, call, dir }
}

const button = (p, name) => p.getByRole('button', { name, exact: true })
const click = (p, name) => button(p, name).click()
const shot = (p, name) => p.screenshot({ path: join(screens, name + '.png') })
const composer = (p) => p.getByRole('textbox', { name: 'Message', exact: true })
const rows = (p) => p.locator('[data-session-row-id] [role="button"]')

async function interruptModule(p, action) {
  let interrupted = false
  await p.route(
    '**/*.wasm',
    async (route) => {
      interrupted = true
      await route.fulfill({ status: 503, headers: { 'Cache-Control': 'no-store' } })
    },
    { times: 1 }
  )
  await action()
  await p
    .getByRole('alert')
    .filter({ hasText: /secure connection module/ })
    .waitFor()
  assert.ok(interrupted)
  assert.equal(await button(p, 'Remove saved access').count(), 0)
}

async function login(label, { mobile = false, register = false } = {}) {
  const context = await browser.newContext({
    viewport: mobile ? { width: 390, height: 844 } : { width: 1320, height: 850 },
    isMobile: mobile,
    hasTouch: mobile,
    deviceScaleFactor: 1,
    colorScheme: 'light',
    acceptDownloads: true
  })
  const p = await context.newPage()
  p.setDefaultTimeout(30000)
  const { origin, username, password } = host.ready
  await p.goto(origin)
  assert.ok(new URL(p.url()).origin === origin)
  if (register) await click(p, 'Create account')
  await p.locator('input[name="username"]').fill(register ? 'test-' + randomBytes(8).toString('hex') : username)
  await p.locator('input[name="password"]').fill(register ? randomBytes(24).toString('hex') : password)
  await p.locator('input[name="label"]').fill(label)
  if (mobile && !register) {
    step('Retrying phone sign in after a failed module download')
    await interruptModule(p, () => click(p, 'Sign in'))
    // The form clears secrets on every submission.
    await p.locator('input[name="password"]').fill(password)
  }
  await click(p, register ? 'Create account' : 'Sign in')
  if (register) {
    const recovery = await p.locator('.bb-secret').innerText()
    await publish(join(root, 'temporary-recovery.json'), { recovery })
    await click(p, 'I saved it')
  }
  await p.locator('.bb-header').waitFor()
  if (mobile && !register) step('Pairing phone by code')
  return p
}

async function approve(label, digits, rights) {
  assert.ok(/^\d{8}$/.test(digits))
  const pending = await host.call('pending', { label })
  assert.ok(pending.digits === digits)
  assert.deepEqual(new Set(pending.scopes), new Set(rights))
  const approved = await host.call('approve', { label, digits, scopes: rights })
  assert.deepEqual(new Set(approved.scopes), new Set(rights))
}

async function pair(p, label, qr = false) {
  const invite = await host.call('invite')
  await button(p, 'Pair a computer').last().click()
  if (qr) {
    const { file } = await host.call('screenshot')
    assert.ok(
      file.startsWith(host.dir + '/screenshot-') && /^screenshot-\d+\.png$/.test(file.slice(host.dir.length + 1))
    )
    await p.getByLabel('Choose QR image').setInputFiles(file)
    await p.locator('.bbp-target').waitFor()
    assert.ok((await p.locator('.bbp-target code').innerText()) === host.ready.hostId)
    for (const name of [/Start sessions/, /Answer questions/]) await p.getByRole('checkbox', { name }).click()
  } else {
    await p.getByLabel('One-time pairing code').fill(invite.code)
    await p.getByText('Files and terminal', { exact: true }).click()
    for (const name of [/Review and import/, /Browse and download/, /Upload and replace/, /Run an interactive/])
      await p.getByRole('checkbox', { name }).click()
  }
  await click(p, 'Request pairing')
  const digits = (await p.getByLabel('Comparison digits').innerText()).replace(/\s/g, '')
  await approve(label, digits, qr ? ['read'] : scopes)
  await click(p, 'Open computer')
  await rows(p).first().waitFor()
  assert.ok((await rows(p).first().getAttribute('aria-label')) === host.ready.title)
  if (!qr) {
    step('Restoring the paired phone after a failed module download')
    await interruptModule(p, () => p.reload())
    let reloaded = false
    const track = (request) => {
      if (request.isNavigationRequest() && request.frame() === p.mainFrame()) reloaded = true
    }
    p.on('request', track)
    try {
      await click(p, 'Try again')
      await rows(p).first().waitFor()
      assert.equal(reloaded, false)
    } finally {
      p.off('request', track)
    }
  }
  await shot(p, qr ? 'desktop-list' : 'mobile-list')
  await rows(p).first().click()
  const latest = p.locator('[data-turn-status]').last()
  await latest.waitFor()
  assert.ok((await latest.getAttribute('data-session-id')) === host.ready.session)
  if (!qr) await latest.getByText(host.ready.prompt, { exact: true }).first().waitFor()
}

async function followUp(p, text) {
  const receipt = await host.call('expectPrompt', { text })
  assert.ok(receipt.session === host.ready.session)
  const turns = p.locator('[data-turn-status="completed"]').filter({ has: p.getByText(text, { exact: true }) })
  await turns.first().waitFor()
  assert.ok((await turns.count()) === 1 && (await turns.first().getAttribute('data-turn-id')) === receipt.turn)
  return receipt
}

const firstMessage = 'Open a separate conversation about the fixture.'

async function desktop(p) {
  step('Preparing paired desktop')
  const label = 'Travel laptop'
  const dir = join(root, 'client')
  await mkdir(dir, { recursive: true, mode: 0o700 })
  await privateDirectory(dir)
  const { username, password } = host.ready
  await publish(join(dir, 'account.json'), { username, password, label })
  step('Client account ready. Start the second native driver.')
  const client = await driver('client')
  assert.ok(client.ready.label === label && client.ready.origin === host.ready.origin)
  const { code } = await host.call('invite')
  const rights = ['read', 'operate', 'respond']
  await client.call('redeem', { scopes: rights, code })
  await approve(label, (await client.call('digits')).digits, rights)
  await client.call('openComputer')
  step('Leaving a phone draft open while another device updates the source session')
  await click(p, 'Show sidebar')
  await click(p, 'New session')
  await composer(p).fill(firstMessage)
  await p.locator('[data-slot="headline-project"]').filter({ hasText: 'remote-workbench' }).waitFor()
  const update = 'Review the fixture while the phone has an unsent draft.'
  await client.call('send', { title: host.ready.title, text: update })
  await host.call('expectPrompt', { text: update })
  await click(p, 'Send')
  await p.getByText(/Review the refreshed settings before sending again/).waitFor()
  assert.equal(await composer(p).inputValue(), firstMessage)
  // Change the source once more while the phone is elsewhere. Reopening
  // the draft must read its original source again before enabling Send.
  await click(p, 'Show sidebar')
  await rows(p).first().click()
  await p.locator('[data-turn-status="completed"]').first().waitFor()
  step('Checking desktop send and phone synchronization')
  const text = 'Confirm this file from the paired desktop.'
  const sent = await client.call('send', { title: host.ready.title, text })
  const result = await followUp(p, text)
  assert.ok(sent.session === result.session && sent.turn === result.turn)
  await client.call('screenshot')
  await shot(p, 'mobile-synchronized')
  await client.call('local')
  await client.call('close')
}

async function transfer(p) {
  step('Checking binary upload and download')
  const name = 'connected-proof.bin'
  const bytes = randomBytes(196613)
  bytes[0] = 0
  await click(p, 'Transfer files')
  const dialog = p.getByRole('dialog', { name: 'Transfer files' })
  await dialog.getByRole('button', { name: /^Download fixture\.txt on / }).waitFor()
  await dialog.locator('input[type=file]').setInputFiles({ name, mimeType: 'application/octet-stream', buffer: bytes })
  await click(dialog, 'Upload file')
  await dialog.getByText(/Upload verified/).waitFor()
  await click(dialog, 'Dismiss')
  await dialog.getByRole('button', { name: /^Download connected-proof\.bin on / }).click()
  await dialog.getByText(/Download verified/).waitFor()
  const [download] = await Promise.all([
    p.waitForEvent('download'),
    dialog.getByRole('link', { name: 'Save file' }).click()
  ])
  assert.ok(download.suggestedFilename() === name && bytes.equals(await readFile(await download.path())))
  await shot(p, 'transfer')
  await click(dialog, 'Close')
  await dialog.waitFor({ state: 'hidden' })
}

async function workspace(p) {
  step('Checking Git changes and the workspace file viewer')
  await click(p, 'Show side panel')
  const chooser = p.locator('[data-slot="panel-open-page"]')
  await chooser.getByRole('button', { name: /Changes/ }).click()
  await p.locator('[data-slot="changes-panel"] [data-change-path="connected-proof.bin"]').waitFor()
  await shot(p, 'changes')
  await click(p.locator('[data-slot="panel-tabs"]'), 'New tab')
  await chooser.getByRole('button', { name: /Files/ }).click()
  await p.locator('[role="treeitem"][title="fixture.txt"]').click()
  await p
    .locator('[data-slot="file-viewer"]')
    .getByText(/BYTEBITE_CODE fixture 42/)
    .first()
    .waitFor()
  await shot(p, 'file')
  await click(p, 'Close side panel')
}

async function terminal(p) {
  step('Checking an interactive shell and closing it')
  const draft = 'Keep this unsent draft on the phone'
  await composer(p).fill(draft)
  await click(p, 'Terminal')
  const dialog = p.getByRole('dialog', { name: 'Terminal' })
  await click(dialog, 'New shell')
  await click(dialog, 'Open shell')
  await click(dialog, 'Paste text')
  await dialog.getByPlaceholder('Paste text here').fill("printf 'REMOTE-%s\\n' READY")
  await click(dialog, 'Send')
  await dialog.locator('.xterm-helper-textarea').press('Enter')
  await dialog.locator('.xterm-rows').getByText('REMOTE-READY', { exact: true }).first().waitFor()
  step('Missing one directory poll without detaching a healthy shell')
  let missed = false
  const isSync = (req) => req.url().endsWith('/api/v1') && req.postDataJSON()?.kind === 'sync'
  const missOne = async (route) => {
    if (!missed && isSync(route.request())) {
      missed = true
      await route.fulfill({ status: 503 })
    } else await route.continue()
  }
  await p.route('**/api/v1', missOne)
  try {
    await p.waitForResponse((res) => res.status() === 503 && isSync(res.request()))
    await p.waitForResponse((res) => res.ok() && isSync(res.request()))
    assert.equal(await button(dialog, 'Paste text').count(), 1)
    assert.equal(await button(dialog, 'Reattach').count(), 0)
  } finally {
    await p.unroute('**/api/v1', missOne)
  }
  step('Interrupting the phone connection and recovering the original shell')
  await p.context().setOffline(true)
  try {
    await dialog.getByText(/Pending input will not be replayed/).waitFor()
    assert.equal(await button(dialog, 'Paste text').count(), 0)
  } finally {
    await p.context().setOffline(false)
  }
  await click(dialog, 'Reattach')
  const rows = dialog.locator('.xterm-rows')
  await rows.getByText('REMOTE-READY', { exact: true }).first().waitFor()
  await click(dialog, 'Paste text')
  await dialog.getByPlaceholder('Paste text here').fill("printf 'AFTER-%s\\n' RECONNECT")
  await click(dialog, 'Send')
  await dialog.locator('.xterm-helper-textarea').press('Enter')
  await rows.getByText('AFTER-RECONNECT', { exact: true }).first().waitFor()
  assert.equal(await rows.getByText('REMOTE-READY', { exact: true }).count(), 1)
  await click(dialog, 'Close shell')
  await click(dialog, 'End processes')
  await dialog.getByText('No open shells', { exact: true }).waitFor()
  await click(dialog, 'Close')
  await dialog.waitFor({ state: 'hidden' })
  assert.equal(await composer(p).inputValue(), draft)
}

async function newSession(p, resumeDraft = false) {
  step(
    resumeDraft
      ? 'Opening a saved phone draft after the source changed'
      : 'Starting a new session in the host project from the phone'
  )
  await click(p, 'Show sidebar')
  await click(p, resumeDraft ? 'New session' : 'New session in remote-workbench')
  const text = resumeDraft ? firstMessage : 'Summarize the existing fixture in a new session.'
  if (resumeDraft) assert.equal(await composer(p).inputValue(), text)
  else await composer(p).fill(text)
  await click(p, 'Send')
  const turn = p.locator('[data-turn-status="completed"]').filter({ has: p.getByText(text, { exact: true }) })
  await turn.first().waitFor()
  const session = await turn.first().getAttribute('data-session-id')
  assert.ok(session && session !== host.ready.session && (await turn.count()) === 1)
  const receipt = await host.call('expectNewSession', { session, text })
  assert.ok(receipt.session === session && receipt.turn === (await turn.first().getAttribute('data-turn-id')))
}

async function revokePhone(p) {
  step('Revoking a live shell and checking the retired grant on both devices')
  await composer(p).fill('Draft scoped to the revoked pairing')
  const drafts = () =>
    p.evaluate(
      () =>
        Object.keys(localStorage).filter((k) => k.startsWith('bytebite.remote.') && k.includes('composerDraft.v2:'))
          .length
    )
  await p.waitForFunction(() =>
    Object.keys(localStorage).some((k) => k.startsWith('bytebite.remote.') && k.includes('composerDraft.v2:'))
  )
  await click(p, 'Terminal')
  const dialog = p.getByRole('dialog', { name: 'Terminal' })
  await click(dialog, 'New shell')
  await click(dialog, 'Open shell')
  await button(dialog, 'Paste text').waitFor()
  await host.call('revoke', { label: 'Phone' })
  await p.getByRole('heading', { name: 'Access unavailable' }).waitFor()
  assert.equal(await dialog.count(), 0)
  assert.equal(await drafts(), 0)
  assert.equal((await host.call('activity')).activity.length, 0)
}

async function run() {
  assert.ok(root && isAbsolute(root) && isAbsolute(process.env.CHROME_BIN))
  await privateDirectory(root)
  screens = join(root, 'screens')
  await mkdir(screens, { mode: 0o700 })
  host = await driver('primary')
  const { origin, username } = host.ready
  assert.ok(/^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}$/.test(origin) && /^native-[a-f0-9]{16}$/.test(username))
  browser = await chromium.launch({
    headless: true,
    executablePath: process.env.CHROME_BIN,
    args: ['--disable-background-networking', '--disable-dev-shm-usage']
  })
  const phone = await login('Phone', { mobile: true })
  await pair(phone, 'Phone')
  step('Checking phone send against the host history')
  const text = 'Can you check fixture.txt again?'
  await composer(phone).fill(text)
  await click(phone, 'Send')
  await followUp(phone, text)
  await shot(phone, 'mobile-session')
  if (native) await desktop(phone)
  await transfer(phone)
  await workspace(phone)
  await terminal(phone)
  step('Pairing a read-only browser from the host QR image')
  const reader = await login('Reader')
  await pair(reader, 'Reader', true)
  await composer(reader).waitFor()
  assert.ok(
    !(await composer(reader).isEditable()) &&
      !(await button(reader, 'Terminal').count()) &&
      !(await button(reader, 'Transfer files').count())
  )
  await shot(reader, 'read-only')
  await host.call('revoke', { label: 'Reader' })
  await reader.getByRole('heading', { name: 'Access unavailable' }).waitFor()
  await composer(phone).waitFor()
  assert.ok(await composer(phone).isEditable())
  step('Checking account isolation')
  const other = await login('Separate browser', { register: true })
  await button(other, 'Pair a computer').last().click()
  const { code } = await host.call('invite')
  const issued = Date.now()
  await other.getByLabel('One-time pairing code').fill(code)
  await click(other, 'Request pairing')
  await other
    .locator('.bbp-panel [role=alert]')
    .filter({ hasText: /This code or request has expired/ })
    .waitFor()
  assert.ok(Date.now() - issued < 60000 && !(await other.getByLabel('Comparison digits').count()))
  if (native) await newSession(phone, true)
  await newSession(phone)
  await revokePhone(phone)
  await host.call('close')
  step('Connected workspace checks passed')
}

try {
  await run()
} catch (error) {
  // Playwright call logs can contain paired credentials, shell output and form values.
  const line = error?.stack?.match(/connected\.mjs:(\d+:\d+)/)?.[1]
  console.error('Connected workspace check failed during ' + stage + (line ? ' at ' + line : ''))
  process.exitCode = 1
} finally {
  await browser?.close().catch(() => {
    process.exitCode = 1
  })
}
