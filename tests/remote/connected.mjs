// Opt in only against the isolated --codex --case remote-access loopback fixtures.
// BYTEBITE_REMOTE_RUN contains primary/ and, with BYTEBITE_REMOTE_CLIENT=1,
// client/. Start the client driver once account.json is ready. Set CHROME_BIN.
// Screenshots, driver requests and accounts belong only in the private run root.
import assert from 'node:assert/strict'
import { randomBytes, randomUUID } from 'node:crypto'
import { privateDirectory, privateFile } from './private-exchange.mjs'
import { lstat, mkdir, readdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { isAbsolute, join } from 'node:path'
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

async function receive(path, timeout = 60000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    try {
      return await privateFile(path)
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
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
/** A phone keeps a Session's tools behind one button. */
async function tool(p, name) {
  const actions = button(p, 'Session actions')
  if ((await actions.count()) && (await actions.getAttribute('aria-expanded')) !== 'true') await actions.click()
  await click(p, name)
}
const tab = (p, name) => click(p.getByRole('navigation', { name: 'Main' }), name)
const shot = (p, name) => p.screenshot({ path: join(screens, name + '.png') })
// File suggestions turn the same Message field into a combobox.
const composer = (p) => p.getByLabel('Message', { exact: true })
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
  await p.getByRole('heading', { name: /^(Choose a computer|No computers yet)$/ }).waitFor()
  if (mobile && !register) step('Connecting the phone')
  return p
}

async function approve(label, digits, rights, { sessionControls = false } = {}) {
  assert.ok(/^\d{8}$/.test(digits))
  const pending = await host.call('pending', { label })
  assert.ok(pending.digits === digits)
  assert.deepEqual(new Set(pending.scopes), new Set(rights))
  const approved = await host.call('approve', { label, digits, scopes: rights, sessionControls })
  assert.deepEqual(new Set(approved.scopes), new Set(rights))
}

async function connect(p, label, readOnly = false) {
  await click(p, readOnly ? 'See your devices' : 'Open Devices')
  await click(p, 'More for ' + host.ready.label)
  await p.getByRole('menuitem', { name: 'Choose access…' }).click()
  const changed = readOnly
    ? [/Start new sessions/, /Answer questions/]
    : [/Review and import/, /Browse and download/, /Upload and replace/, /Use a terminal/]
  for (const name of changed) await p.getByRole('checkbox', { name }).click()
  await click(p, 'Ask for access')
  const digits = (await p.locator('[data-slot="comparison-digits"]').innerText()).replace(/\s/g, '')
  await approve(label, digits, readOnly ? ['read'] : scopes)
  await rows(p).first().waitFor()
  assert.ok((await rows(p).first().getAttribute('aria-label')) === host.ready.title)
  if (!readOnly) {
    step('Restoring the connected phone after a failed module download')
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
  await shot(p, readOnly ? 'desktop-list' : 'mobile-list')
  await rows(p).first().click()
  const latest = p.locator('[data-turn-status]').last()
  await latest.waitFor()
  assert.ok((await latest.getAttribute('data-session-id')) === host.ready.session)
  if (!readOnly) await latest.getByText(host.ready.prompt, { exact: true }).first().waitFor()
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
  const rights = ['read', 'operate', 'respond']
  await client.call('connect', { computer: host.ready.label })
  await approve(label, (await client.call('digits')).digits, rights, { sessionControls: true })
  await client.call('openComputer', { computer: host.ready.label })
  step('Keeping the desktop scene and remote draft across settings and computer changes')
  await client.call('sharedWindow', { computer: host.ready.label, title: host.ready.title })
  step('Archiving and restoring from a different computer and sharing read progress with the phone')
  await click(p, 'Back to sessions')
  const { session, label: computer } = host.ready
  await client.call('organize', { session, computer })
  await p.locator('[data-session-row-id][data-unread="true"]').first().waitFor()
  await rows(p).first().click()
  await p.locator('[data-turn-status="completed"]').first().waitFor()
  await client.call('expectRead', { session })
  await secondComputer(p, client, label)
  step('Leaving a phone draft open while another device updates the source session')
  await click(p, 'Back to sessions')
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
  await click(p, 'Back to sessions')
  await rows(p).first().click()
  await p.locator('[data-turn-status="completed"]').first().waitFor()
  step('Checking the host model choice and phone synchronization')
  const draft = 'Keep this draft while the other device works.'
  await composer(p).fill(draft)
  const input = await composer(p).elementHandle()
  const previous = await p.locator('[data-turn-status="completed"]').last().elementHandle()
  const text = 'Confirm this file from the paired desktop.'
  const sent = await client.call('send', { title: host.ready.title, text, alternate: true })
  const result = await followUp(p, text)
  assert.ok(sent.session === result.session && sent.turn === result.turn)
  assert.equal(result.model, 'alternate')
  await p
    .getByRole('button', { name: /^Model and options/ })
    .filter({ hasText: 'Alternate' })
    .waitFor()
  assert.ok(await previous.evaluate((node) => node.isConnected), 'existing turn stayed mounted')
  assert.ok(await input.evaluate((node) => node.isConnected), 'composer stayed mounted')
  assert.equal(await composer(p).inputValue(), draft)
  await previous.dispose()
  await input.dispose()
  await composer(p).fill('')
  await client.call('screenshot')
  await shot(p, 'mobile-synchronized')
  step('Forking a response without redirecting the other reader')
  const branchText = 'Check the fixture from this branch.'
  const { branch } = await client.call('fork', { source: session, text: branchText })
  await host.call('expectFork', { branch, text: branchText })
  assert.equal(await p.locator('[data-turn-status]').last().getAttribute('data-session-id'), session)
  assert.equal(await p.getByText(branchText, { exact: true }).count(), 0)
  await client.call('local')
  await childApproval(p, client, label)
  await client.call('close')
}

async function childApproval(p, client, label) {
  step('Opening a subagent request from the other computer on the phone')
  const { session } = await client.call('subagentRequest')
  assert.ok(session && session !== host.ready.session)
  await click(p, 'Back to sessions')
  const from = p.getByRole('group', { name: 'Show sessions from' })
  await click(from, label)
  await rows(p).first().click()
  const approval = p.getByLabel('Approval request', { exact: true })
  await approval.waitFor()
  const parent = p.locator('[data-turn-status]').last()
  assert.equal(await parent.getAttribute('data-session-id'), session)
  assert.match(await approval.innerText(), /Ping:/)
  const children = p.locator('[data-slot="child-work-group"]')
  await children.filter({ hasText: /2 subagents/ }).waitFor()
  await shot(p, 'mobile-subagent-request')
  step('Confirming one child decision on the right host')
  await click(p, 'Run once')
  await approval.waitFor({ state: 'hidden' })
  assert.equal((await client.call('expectSubagents')).session, session)
  // Completed work folds on each device independently. Inspect the settled parent.
  const settled = p.locator(`[data-session-id="${session}"][data-turn-status="completed"]`)
  const work = settled.locator('[data-slot="turn-line"]')
  await work.waitFor()
  if ((await work.getAttribute('aria-expanded')) === 'false') await work.click()
  await settled
    .locator('[data-slot="child-work-group"]')
    .filter({ hasText: /1 failed/ })
    .waitFor()
  await shot(p, 'mobile-subagents')
  await click(p, 'Back to sessions')
  await click(from, host.ready.label)
  await rows(p).first().click()
  await p.locator('[data-turn-status="completed"]').first().waitFor()
  assert.equal(await parent.getAttribute('data-session-id'), host.ready.session)
}

async function secondComputer(p, client, label) {
  step('Connecting the phone to a second computer while the first stays connected')
  await click(p, 'Back to sessions')
  await tab(p, 'Devices')
  await click(p, 'Connect to ' + label)
  const digits = (await p.locator('[data-slot="comparison-digits"]').innerText()).replace(/\s/g, '')
  await client.call('approve', { label: 'Phone', digits })
  const connected = p.getByRole('status').filter({ hasText: /^Connected$/ })
  await connected.waitFor()
  const from = p.getByRole('group', { name: 'Show sessions from' })
  for (const name of [host.ready.label, label]) await button(from, name).waitFor()
  await click(from, host.ready.label)
  await rows(p).first().waitFor()
  assert.ok((await p.locator('[data-slot="session-device"]').first().innerText()).trim() === host.ready.label)
  // Two endpoints of one key would push each other off the relay within a few seconds.
  await wait(6000)
  assert.equal(await connected.count(), 1)
  await rows(p).first().click()
  await connected.waitFor()
  await p.locator('[data-turn-status="completed"]').first().waitFor()
  const text = 'Answer while two computers are connected.'
  await composer(p).fill(text)
  await click(p, 'Send')
  await followUp(p, text)
  await shot(p, 'mobile-two-computers')
}

async function transfer(p) {
  step('Checking binary upload and download')
  const name = 'connected-proof.bin'
  const bytes = randomBytes(196613)
  bytes[0] = 0
  await tool(p, 'Transfer files')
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
  await tool(p, 'Show side panel')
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
  await tool(p, 'Terminal')
  const dialog = p.getByRole('dialog', { name: 'Terminal' })
  await click(dialog, 'New shell')
  await click(dialog, 'Open shell')
  if (process.platform === 'win32') {
    step('Waiting for PowerShell to finish starting')
    await dialog
      .locator('.xterm-rows')
      .getByText(/PS\s+[A-Za-z]:\\/)
      .first()
      .waitFor()
  }
  await click(dialog, 'Paste text')
  await dialog
    .getByPlaceholder('Paste text here')
    .fill(process.platform === 'win32' ? "Write-Output ('REMOTE-' + 'READY')" : "printf 'REMOTE-%s\\n' READY")
  await click(dialog, 'Send')
  await dialog.locator('.xterm-helper-textarea').press('Enter')
  step('Checking interactive command output')
  await dialog.locator('.xterm-rows').getByText('REMOTE-READY', { exact: true }).first().waitFor()
  step('Missing one directory poll without detaching a healthy shell')
  let missed = false
  const isSync = (req) => req.url().endsWith('/api/v2') && req.postDataJSON()?.kind === 'sync'
  const missOne = async (route) => {
    if (!missed && isSync(route.request())) {
      missed = true
      await route.fulfill({ status: 503 })
    } else await route.continue()
  }
  await p.route('**/api/v2', missOne)
  try {
    await p.waitForResponse((res) => res.status() === 503 && isSync(res.request()))
    await p.waitForResponse((res) => res.ok() && isSync(res.request()))
    assert.equal(await button(dialog, 'Paste text').count(), 1)
    assert.equal(await button(dialog, 'Reattach').count(), 0)
  } finally {
    await p.unroute('**/api/v2', missOne)
  }
  step('Interrupting the phone connection and recovering the original shell')
  const mountedTurn = await p.locator('[data-turn-status="completed"]').last().elementHandle()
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
  await dialog
    .getByPlaceholder('Paste text here')
    .fill(process.platform === 'win32' ? "Write-Output ('AFTER-' + 'RECONNECT')" : "printf 'AFTER-%s\\n' RECONNECT")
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
  assert.ok(await mountedTurn.evaluate((node) => node.isConnected), 'the conversation stayed mounted across reconnect')
  await mountedTurn.dispose()
}

async function chooseFirstModel(p) {
  step('Granting session management to the paired phone with a draft open')
  const picker = p.getByRole('button', { name: /^Model and options/ })
  const source = picker.filter({ hasText: 'Alternate' })
  await source.click()
  const locked = p.getByText(/Your devices.*Allow managing sessions/)
  await locked.waitFor()
  await p.keyboard.press('Escape')
  await locked.waitFor({ state: 'hidden' })
  const attach = button(p, 'Attach file')
  assert.equal(await attach.isVisible(), false)

  // A reconnect may finish before the host replies. Wait for a newly granted action.
  await host.call('allowPhoneManagement')
  await attach.waitFor()
  await p
    .getByRole('status')
    .filter({ hasText: /^Connected$/ })
    .waitFor()
  await source.waitFor()
  assert.equal(await composer(p).inputValue(), firstMessage)

  step('Choosing a different model for the first message only')
  await source.click()
  await click(p, 'Change model, Alternate')
  await p.getByRole('option', { name: /Scripted Codex model/ }).click()
  await picker.filter({ hasText: 'Scripted Codex model' }).waitFor()
  if ((await picker.getAttribute('aria-expanded')) === 'true') await p.keyboard.press('Escape')
  await p.getByPlaceholder('Search models').waitFor({ state: 'detached' })
  assert.equal(await composer(p).inputValue(), firstMessage)
}

async function attachFirstMessage(p) {
  step('Attaching a text file to the first phone message')
  const name = 'phone-note.txt'
  const buffer = Buffer.from('Phone note · fixture 42\n')
  const [chooser] = await Promise.all([p.waitForEvent('filechooser'), click(p, 'Attach file')])
  await chooser.setFiles({ name, mimeType: 'text/plain', buffer })
  const attachments = p.getByRole('list', { name: 'Attachments', exact: true })
  await attachments.getByText(name, { exact: true }).waitFor()
  await attachments.getByRole('img', { name: 'Uploading' }).waitFor({ state: 'hidden' })
  assert.equal(await composer(p).inputValue(), firstMessage)
  await p.getByRole('button', { name: /^Permissions: / }).waitFor()
  await shot(p, 'mobile-attachment')
  return { name, sizeBytes: buffer.length }
}

async function newSession(p, resumeDraft = false) {
  step(
    resumeDraft
      ? 'Opening a saved phone draft after the source changed'
      : 'Starting a new session in the host project from the phone'
  )
  await click(p, 'Back to sessions')
  if (!resumeDraft) await click(p, 'Activity view') // It opens on Activity; a press shows Projects.
  await click(p, resumeDraft ? 'New session' : 'New session in remote-workbench')
  const text = resumeDraft ? firstMessage : 'Summarize the existing fixture in a new session.'
  let attachment
  if (resumeDraft) {
    assert.equal(await composer(p).inputValue(), text)
    await chooseFirstModel(p)
    attachment = await attachFirstMessage(p)
  } else await composer(p).fill(text)
  await click(p, 'Send')
  const turn = p.locator('[data-turn-status="completed"]').filter({ has: p.getByText(text, { exact: true }) })
  await turn.first().waitFor()
  const session = await turn.first().getAttribute('data-session-id')
  assert.ok(session && session !== host.ready.session && (await turn.count()) === 1)
  const receipt = await host.call('expectNewSession', { session, text, attachment })
  assert.ok(receipt.session === session && receipt.turn === (await turn.first().getAttribute('data-turn-id')))
  if (resumeDraft) {
    assert.equal(receipt.model, 'scripted-model')
    assert.equal(receipt.sourceModel, 'alternate')
  }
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
  await tool(p, 'Terminal')
  const dialog = p.getByRole('dialog', { name: 'Terminal' })
  await click(dialog, 'New shell')
  await click(dialog, 'Open shell')
  await button(dialog, 'Paste text').waitFor()
  await host.call('revoke', { label: 'Phone' })
  // The second desktop signed out before, so no computer is left to show.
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
  step('Starting an isolated Chromium profile')
  browser = await chromium.launch({
    headless: true,
    executablePath: process.env.CHROME_BIN,
    args: ['--disable-background-networking', '--disable-dev-shm-usage']
  })
  const phone = await login('Phone', { mobile: true })
  await connect(phone, 'Phone')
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
  step('Connecting a read-only browser')
  const reader = await login('Reader')
  await connect(reader, 'Reader', true)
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
  await other.getByRole('heading', { name: 'No computers yet' }).waitFor()
  assert.equal(await other.getByText(host.ready.label).count(), 0)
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
