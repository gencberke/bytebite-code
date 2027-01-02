import assert from 'node:assert/strict'
import { readFile, rename } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { executableName } from '../../scripts/toolchain.mjs'
import {
  alive,
  chooseHarness,
  CodexApp,
  exists,
  jsonLines,
  modelPickerSelector,
  until,
  waitForPopoverControl
} from './codex-app.mjs'
import { acpImage, pastePhoto } from './attachments.mjs'
import { enqueue } from './queued-work.mjs'
import { chooseMode } from './work-modes.mjs'
import { openProviders, closeProviders } from './provider-profiles.mjs'

// GEN-302 on the assembled app (D-76): an OpenCode Session through the scripted OpenCode peer's
// `subagent-stop-question` scenario, whose first prompt starts a child that works until the app stops
// it, and whose reopened conversation asks one question. Only the peer is scripted.

const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`
const extraRegions = { settingsPage: '[data-slot="settings-page"]', modeMenu: '[role="menu"][data-state="open"]' }

export class OpenCodeApp extends CodexApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id, 'ordinary')
    this.environment = {
      BYTEBITE_CODE_OPENCODE_EXECUTABLE: join(dirname(binary), executableName('bytebite-code-scripted-opencode')),
      BYTEBITE_CODE_OPENCODE_SCENARIO: id === 'opencode-steer' ? 'steer' : 'subagent-stop-question',
      BYTEBITE_CODE_OPENCODE_CONTROL_DIR: this.control
    }
  }
  launches() {
    return jsonLines(join(this.control, 'launches.jsonl'))
  }
  /** Every frame the app wrote to the peer, across its launches. */
  received() {
    // The peer may still be appending a frame while it is read (jsonLines keeps whole lines).
    return jsonLines(join(this.control, 'received'))
  }
  async gone() {
    await super.gone()
    for (const { pid } of await this.launches())
      await until(() => !alive(pid), `owned OpenCode process ${pid} gone`, 10000)
  }
}

const turns = (app) => app.browser.$$('[data-turn-status]')
const lastTurn = async (app) => (await turns(app)).at(-1)?.getAttribute('data-turn-status')

export async function openCodeSteer(app) {
  const { browser } = app
  await chooseHarness(browser, 'OpenCode', 45000)
  const composer = browser.$('textarea[aria-label="Message"]')
  await until(async () => !(await composer.getProperty('readOnly')), 'OpenCode ready', 45000)
  await app.send('Run a command')
  await until(async () => (await lastTurn(app)) === 'working' && !(await composer.getProperty('readOnly')), 'working')
  await pastePhoto(app, 'working.png')
  await enqueue(app, 'Use this photo', 1)
  const steer = browser.$('[data-slot="queued-messages"]').$('button=Steer')
  await until(() => steer.isEnabled(), 'OpenCode accepts image steering')
  await steer.click()
  await until(async () => (await lastTurn(app)) === 'completed', 'OpenCode completed the steered Turn')
  const frames = await app.received()
  const injected = frames.filter((frame) => frame.method === '_session/steering')
  assert.equal(injected.length, 1)
  assert.deepEqual(injected[0].params.prompt[0], { type: 'text', text: 'Use this photo' })
  assert.deepEqual(injected[0].params.prompt[2], acpImage)
  assert.equal(frames.filter((frame) => frame.method === 'session/prompt').length, 1)
  assert.equal((await turns(app)).length, 1)
  assert.equal(await browser.$('[data-slot="queued-messages"]').isExisting(), false)
  await app.capture('opencode-photo-steer')
}

export async function openCodeStates(app, { shot }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app
  const composer = browser.$('textarea[aria-label="Message"]')

  // OpenCode chosen from the harness strip; its models carry their ids.
  await chooseHarness(browser, 'OpenCode', 45000)
  const picker = browser.$('button[aria-label="Model and options, OpenCode"]')
  await until(
    async () => (await picker.isExisting()) && !(await composer.getProperty('readOnly')),
    'OpenCode workspace and catalog ready',
    45000
  )
  await browser.$(modelPickerSelector).click()
  await browser.$('[role="group"][aria-label="Harness"]').waitForDisplayed()
  observed.pickerText = await browser
    .$('[role="dialog"][data-state="open"]')
    .getText()
    .catch(() => null)
  await shot(app, 'opencode-model-picker', { keepFocus: true, extraRegions })
  await until(async () => {
    if ((await browser.$(modelPickerSelector).getAttribute('aria-expanded')) !== 'true') return true
    await browser.keys('Escape')
    return false
  }, 'model picker closed')

  const permissions = browser.$('button[aria-label^="Permissions:"]')
  await permissions.waitForDisplayed()
  observed.permissions = await permissions.getAttribute('aria-label')
  assert.equal(observed.permissions, 'Permissions: Full access', 'OpenCode runs in Full access')
  assert.equal(await browser.$('button=Plan').isExisting(), false, 'no Plan control')
  await shot(app, 'opencode-composer-idle', { extraRegions })
  // Switching modes changes how OpenCode is launched.
  await permissions.click()
  const menu = browser.$('[role="menu"][data-state="open"]')
  await browser.keys('ArrowDown')
  await waitForPopoverControl(browser, menu)
  observed.modeMenu = await menu.getText()
  assert.match(observed.modeMenu, /Full access/)
  assert.match(observed.modeMenu, /Ask/)
  assert.match(observed.modeMenu, /Read only/)
  assert.doesNotMatch(observed.modeMenu, /\bAuto\b/)
  await shot(app, 'opencode-mode-menu', { keepFocus: true, extraRegions })
  await browser.keys('Escape')
  await menu.waitForDisplayed({ reverse: true })

  // A Turn whose own subagent works on; Stop closes the process and sends no cancel (D-76).
  await app.send('Delegate a sleep probe to a subagent.')
  const child = browser.$('[data-slot="child-work-row"]')
  await child.waitForDisplayed({ timeout: 30000 })
  await until(() => child.$('[data-slot="child-work-mark"][data-state="running"]').isExisting(), 'the subagent works')
  observed.childRunning = await child.getText()
  const [first] = await until(async () => {
    const launches = await app.launches()
    return launches.length === 1 && launches
  }, 'one OpenCode process')
  assert.equal(first.config_content, null, 'launched without OPENCODE_CONFIG_CONTENT')
  const modes = (await app.received()).filter(
    (frame) => frame.method === 'session/set_config_option' && frame.params?.configId === 'mode'
  )
  observed.modeSettings = modes.map((frame) => frame.params.value)
  // The conversation opens in `build`, Full access; nothing may move it to `plan`.
  assert.ok(
    observed.modeSettings.every((value) => value === 'build'),
    'no mode other than build is set'
  )
  await app.capture('opencode-subagent-working')
  // OC5: open the running child's own work, not just its summary in chat.
  const childId = await child.getAttribute('data-child-id')
  await child.$('button').click()
  const detail = browser.$('[data-slot="child-work-panel"]')
  await detail.waitForDisplayed()
  await until(async () => (await detail.getAttribute('data-child-id')) === childId, 'the selected child opens')
  assert.match(await detail.$('h3').getText(), /Echo probe/)
  await until(async () => /sleep 30/.test(await detail.getText()), 'the child shows its command')
  observed.childDetail = await detail.getText()
  await app.capture('opencode-subagent-detail')
  await browser.$('button[aria-label="Stop the agent"]').click()
  await until(async () => (await lastTurn(app)) === 'interrupted', 'the Turn ends Interrupted', 30000)
  await until(() => !alive(first.pid), 'Stop closed the OpenCode process', 10000)
  // The settled Turn folds its work; open it as a reader does and read the line afresh.
  for (const bar of await browser.$$('[data-slot="turn-line"][aria-expanded="false"]')) await bar.click()
  const stoppedLine = () =>
    browser.execute(() => document.querySelector('[data-slot="child-work-row"]')?.textContent ?? '')
  await until(async () => /stopped|outcome/.test(await stoppedLine()), 'the subagent ends with the Stop')
  observed.childStopped = await stoppedLine()
  observed.cancelSent = (await app.received()).some((frame) => frame.method === 'session/cancel')
  assert.equal(observed.cancelSent, false, 'no session/cancel with a child open')
  assert.equal(await exists(join(app.control, 'violation')), false, 'the peer saw no protocol violation')
  await app.capture('opencode-stopped')

  // OC2: the follow-up loads the conversation in a new process and asks on one card.
  await app.send('Ask me which color to use.')
  await until(async () => (await turns(app)).length === 2, 'the follow-up Turn')
  const card = browser.$('[data-question-request]')
  await card.waitForDisplayed({ timeout: 30000 })
  assert.equal((await browser.$$('[data-question-request]')).length, 1)
  assert.match(await card.getText(), /Which color\?/)
  assert.match(await card.getText(), /Cool/)
  assert.equal(await browser.$('[data-slot="live-task-list"]').isExisting(), false)
  await app.capture('opencode-question')
  await card.$('[role="radio"]*=Blue').click()
  await card.$('button=Submit').click()
  await until(async () => (await lastTurn(app)) === 'completed', 'the follow-up completes', 30000)
  const answers = (await app.received()).filter((frame) => frame.result?.action)
  assert.deepEqual(
    answers.map((frame) => frame.result),
    [{ action: 'accept', content: { q0: 'Blue' } }]
  )
  assert.equal(await card.isExisting(), false)
  const followUp = (await turns(app)).at(-1).$('[data-slot="turn-line"]')
  if ((await followUp.getAttribute('aria-expanded')) === 'false') await followUp.click()
  const receipt = browser.$('[data-question-receipt]')
  await receipt.waitForDisplayed()
  await until(async () => /Blue/.test(await receipt.getText()), 'the receipt shows the selected answer')
  observed.receipt = await receipt.getText()
  assert.doesNotMatch(observed.receipt, /Red/)
  assert.equal(await exists(join(app.control, 'violation')), false, 'the peer accepted the answer')
  const launches = await app.launches()
  observed.launches = launches.map(({ pid }) => pid)
  assert.equal(launches.length, 2, 'the follow-up started one new OpenCode process')
  assert.ok(
    (await app.received()).some((frame) => frame.method === 'session/load'),
    'the new process loaded the conversation'
  )
  await app.capture('opencode-resumed')

  await chooseMode(app, 'Ask')
  await app.send('Write hello.txt after approval.')
  await until(async () => (await turns(app)).length === 3, 'the Manual Turn')
  const approval = browser.$('[aria-label="Approval request"]')
  await approval.waitForDisplayed({ timeout: 30000 })
  assert.match(await approval.getText(), /hello\.txt/)
  const progress = browser.$('[data-slot="live-task-list"]')
  await progress.waitForDisplayed()
  assert.equal(await progress.getAttribute('aria-label'), 'Tasks 1/2')
  assert.match(await progress.getText(), /Write hello\.txt/)
  await app.capture('opencode-manual-approval')
  await app.choose('Allow once')
  await until(async () => (await lastTurn(app)) === 'completed', 'Manual edit completes')
  assert.equal((await app.launches()).length, 3)
  assert.equal(await approval.isExisting(), false)
  assert.equal(await progress.isExisting(), false)
  assert.equal((await app.received()).filter((frame) => frame.result?.outcome?.optionId === 'once').length, 1)

  const edit = (await turns(app)).at(-1)
  await edit.$('[data-slot="turn-line"]').click()
  await edit.$('[data-slot="task-list"][aria-label="Tasks 2/2"]').waitForDisplayed()

  const greeting = join(app.workspace, 'hello.txt')
  assert.equal(await readFile(greeting, 'utf8'), 'hi\n')
  await rename(greeting, join(app.workspace, 'approved.txt'))
  const pendingEdit = () => browser.$('[aria-label="Approval request"]')
  await app.send('Ask before writing hello.txt again.')
  await pendingEdit().waitForDisplayed({ timeout: 30000 })
  await app.choose('Decline')
  await until(async () => (await lastTurn(app)) === 'interrupted', 'denied edit ends Interrupted')
  assert.equal(await exists(greeting), false)
  assert.equal(await pendingEdit().isExisting(), false)
  await app.capture('opencode-manual-denied')

  await app.send('Ask before retrying hello.txt.')
  await pendingEdit().waitForDisplayed({ timeout: 30000 })
  await browser.$('button[aria-label="Stop the agent"]').click()
  await until(async () => (await lastTurn(app)) === 'interrupted', 'Stop during approval ends Interrupted')
  assert.equal(await pendingEdit().isExisting(), false)
  assert.equal(await exists(greeting), false)
  const frames = await app.received()
  observed.approvalAnswers = frames.flatMap((frame) => frame.result?.outcome?.optionId ?? [])
  assert.deepEqual(observed.approvalAnswers, ['once', 'reject'])
  assert.equal(frames.filter((frame) => frame.method === 'session/cancel').length, 1)
  assert.equal(await exists(join(app.control, 'violation')), false)
  await app.capture('opencode-manual-stop')

  // Settings → Providers lists OpenCode with its mark.
  await openProviders(app)
  const row = browser.$('[data-provider-instance="opencode"]')
  await row.waitForDisplayed({ timeout: 15000 })
  observed.providerRow = await row.getText()
  await shot(app, 'opencode-providers', { extraRegions })
  await closeProviders(app)
}

const pending = ['Pending fixture', 'Test app']
const openCodePairs = [
  ['opencode-composer-idle', 'composer', 'composer/work-modes', 'openCodeIdle'],
  ['opencode-mode-menu', 'center', 'composer/work-modes', 'openCodeModeMenu'],
  ['opencode-model-picker', 'center', 'new-session/new-session', 'providerPickerOpenCode'],
  ['opencode-providers', 'settingsPage', 'settings/provider-management', 'ready']
]
export const openCodeComparison = {
  fixtures: openCodePairs.map(([, , file, state]) => [file, state]),
  pairs: openCodePairs.map(([app, region, file, state]) => ({
    id: `${app}-${state}`,
    design: [shotName(file, state), 'root'],
    app: [app, region],
    labels: pending
  }))
}
