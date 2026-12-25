import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { ClaudeApp } from './claude-app.mjs'
import { inspect } from './durable-history.mjs'
import { alive, exists, jsonLines, modelPickerSelector, until } from './codex-app.mjs'

// GEN-69 on the assembled app: a scripted Codex parent calls `delegate` through the app's own
// agent endpoint, from its own process, and the child runs on the scripted Claude peer, whose
// `approval` scenario asks to Write approved.txt. Only the two external peers are scripted; the
// endpoint, engine, store, adapters and screens are the real ones.

const title = 'Fixture check'
const brief = 'Write approved.txt in the shared folder, then report.'
const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`
const childWork = 'session-timeline/child-work'
const delegatedArchive = 'session-list/delegated-archive'
const extraRegions = { dialog: '[role="dialog"]', archiveWait: '[data-slot="archive-wait"]' }

export class DelegationApp extends ClaudeApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id, 'approval')
    this.environment.BYTEBITE_CODE_CODEX_SCENARIO = 'delegate'
  }
  async open() {
    await super.open()
    await writeFile(
      join(this.control, 'delegate.json'),
      // Manual, narrower than the parent's Accept edits: the scripted Write asks only there.
      JSON.stringify({
        brief,
        title,
        provider_instance: 'claude',
        model: 'haiku',
        effort: this.id === 'delegation' ? 'high' : undefined,
        permission_level: 'manual'
      })
    )
    // The scripted Claude answers an interrupt at once, as the real CLI ends its Turn.
    await writeFile(join(this.control, 'terminal'), 'release\n')
  }
  /** Both peers' owned processes, the Codex parent's and the Claude children's, have exited. */
  async gone() {
    const traces = [
      ...(await jsonLines(join(this.trace, 'codex.jsonl'))).filter(
        (r) => r.direction === 'spawn' || r.direction === 'owned-child'
      ),
      ...(await this.records()).filter((r) => r.direction === 'spawn')
    ]
    const pids = [...new Set(traces.flatMap((r) => [r.message.pid, r.message.wrapperPid]).filter(Boolean))]
    for (const pid of pids) await until(() => !alive(pid), `owned provider process ${pid} gone`, 10000)
    this.result.ownedPids = pids
    this.result.processCleanup = pids.length ? 'verified' : 'none recorded'
  }
  journal() {
    return jsonLines(join(this.control, 'peer.jsonl'))
  }
}

const report = 'Halfway: the folder is readable. Writing the check next.'

/**
 * The same parent, whose first Turn goes on working after `delegate` until `finish-turn`: what
 * its child sends meanwhile is pushed into that Turn (D-79). The child, on the scripted Claude's
 * `text` scenario at its parent's own level, reports to its parent and replies on `release-report`.
 */
export class DelegationPushApp extends DelegationApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id)
    this.environment.BYTEBITE_CODE_CLAUDE_SCENARIO = 'text'
  }
  async open() {
    await super.open()
    // At its parent's level: the `text` scenario asks for nothing.
    await writeFile(
      join(this.control, 'delegate.json'),
      JSON.stringify({ brief, title, provider_instance: 'claude', model: 'haiku' })
    )
    await writeFile(join(this.control, 'delegate-hold'), 'hold\n')
    // The peer echoes the exact note as model input on the current Turn.
    // Without that evidence a pushed result is delivered again when the Turn ends, marked as a possible repeat.
    await writeFile(join(this.control, 'inject-read'), 'read\n')
    await writeFile(join(this.control, 'report-parent'), `${report}\n`)
  }
}

/** Waits until the harness is offered and checked, without choosing it. */
async function harnessReady(browser, name) {
  const trigger = browser.$(modelPickerSelector)
  const option = browser.$(`[role="group"][aria-label="Harness"] button[aria-label*="${name}"]`)
  await until(
    async () => {
      if ((await trigger.getAttribute('aria-expanded')) !== 'true') await trigger.click()
      return (await option.isExisting()) && (await option.getAttribute('aria-disabled')) !== 'true'
    },
    `${name} checked and offered`,
    45000
  )
  await until(async () => {
    if ((await trigger.getAttribute('aria-expanded')) !== 'true') return true
    await browser.keys('Escape')
    return false
  }, 'model picker closed')
}

/** The parent's message, its `delegate` call and the child it started. */
async function delegate(app, message) {
  const before = (await app.journal()).filter((entry) => entry.stage === 'delegate-call').length
  await app.send(message)
  const call = await until(
    async () => (await app.journal()).filter((entry) => entry.stage === 'delegate-call')[before],
    'the parent called delegate through the endpoint',
    30000
  )
  const reply = call.value.reply
  const task = reply?.body?.result?.structuredContent
  assert.ok(task?.session_id && task?.task_id, `delegate answered: ${JSON.stringify(reply)}`)
  assert.equal(reply.status, 200)
  const parent = await app.browser.$('[data-session-id]').getAttribute('data-session-id')
  return { parent, child: task.session_id, task: task.task_id, reply: task }
}

const sidebarRows = (app) =>
  app.browser.execute(() =>
    [...document.querySelectorAll('aside[aria-label="Sessions"] [data-session-row-id]')].map(
      (row) => row.dataset.sessionRowId
    )
  )
const rowState = (app, id) => app.browser.$(`[data-session-row-id="${id}"]`).getAttribute('data-session-state')
const childApproval = (app, child) => app.browser.$(`[data-request-session-id="${child}"]`)
const turns = (app) => app.browser.$$('[data-turn-status]')
/** Read-only: where the parent's timeline rests, and how far its end is. */
const historyScroll = (app) =>
  app.browser.execute(() => {
    const element = document.querySelector('[data-slot="history-scroll"]')
    return element && { top: element.scrollTop, maximum: element.scrollHeight - element.clientHeight }
  })
const inputText = (input) => (input ?? []).map((part) => part.text ?? '').join('\n')
const laterPrompts = async (app) =>
  (await app.journal()).filter((entry) => entry.stage === 'delegate-prompt').map((entry) => entry.value)
/** The results the parent's agent received; the notice that its child asks is not one. */
const deliveries = async (app) =>
  (await laterPrompts(app)).filter((entry) => inputText(entry.input).startsWith('[ByteBite Code] Delegated task '))
/** The parent's agent is told once that its child asks, in a Turn of its own that must settle. */
async function awaitRequestNotice(app, count = 1) {
  await until(
    async () =>
      (await laterPrompts(app)).filter((entry) =>
        inputText(entry.input).startsWith('[ByteBite Code] Your delegated task ')
      ).length === count,
    "the parent's agent was told that its child asks",
    30000
  )
  await until(async () => {
    const all = await turns(app)
    for (const turn of all) if ((await turn.getAttribute('data-turn-status')) !== 'completed') return false
    return all.length >= 2
  }, "the notice's Turn completed in the parent")
}

/** Holds `check` true for `ms`: an absence can only be watched for a bounded time. */
async function stays(check, description, ms = 3000) {
  const end = Date.now() + ms
  while (Date.now() < end) {
    assert.ok(await check(), description)
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
}

/** The child's approval waits in the parent's dock, named with the task's title. */
async function awaitChildApproval(app, ids) {
  const card = childApproval(app, ids.child)
  await card.waitForDisplayed({ timeout: 30000 })
  const text = await card.getText()
  assert.match(text, new RegExp(`${title}: `), 'the card names the child')
  assert.match(text, /approved\.txt/, 'and the Write it asks for')
  return card
}

// A limited delivery keeps its own child line through a restart and one manual Resume.
export async function delegationLimit(app) {
  const { browser } = app
  await harnessReady(browser, 'Claude')
  const ids = await delegate(app, 'Have the fixture check delegated to Claude.')
  const card = await awaitChildApproval(app, ids)
  await awaitRequestNotice(app)
  await app.gate('limit-delivery')
  await card.$('button[aria-label="Allow once"]').click()
  const notice = () => app.browser.$('[data-slot="limit-notice"]')
  const resume = () => notice().$('button=Resume turn')
  await notice().waitForDisplayed({ timeout: 30000 })
  assert.ok(await resume().isDisplayed())
  assert.ok(await browser.$('[data-slot="queued-messages"]').$('button=Resume queue').isDisplayed())
  const original = inputText((await deliveries(app))[0].input)
  assert.ok(original.includes(ids.task))
  await app.capture('limited-delivery')
  await app.close()
  await app.open()
  await app.selectSession(ids.parent, { expand: false })
  await resume().waitForDisplayed()
  assert.equal((await laterPrompts(app)).length, 2, 'only the Request and the first delivery before Resume')
  await resume().click()
  await until(async () => {
    const current = await turns(app)
    return current.length === 4 && (await current[3].getAttribute('data-turn-status')) === 'completed'
  }, 'retried delivery completed')
  const prompts = await laterPrompts(app)
  assert.equal(prompts.length, 3, 'one more prompt after Resume')
  assert.equal(
    inputText(prompts[2].input),
    original.replace('[ByteBite Code] ', '[ByteBite Code] This may repeat a result you already received.\n')
  )
  const retry = (await turns(app))[3]
  assert.equal(await retry.$('[data-slot="user-message"]').isExisting(), false)
  assert.doesNotMatch(await retry.getText(), /Continue where you left off/)
  const lines = await retry.$$('[data-slot="child-work-end-line"]')
  assert.equal(lines.length, 1)
  const line = await lines[0].getText()
  assert.ok(line.includes(title), line)
  assert.ok(await lines[0].$('[data-slot="provider-mark"][title="Claude"]').isExisting())
  app.result.observations = { task: ids.task, line, promptsAfterFirstTurn: prompts.length }
  await app.capture('resumed-delivery')
}

export async function delegationStates(app, { shot }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app
  await harnessReady(browser, 'Claude')
  const ids = await delegate(app, 'Have the fixture check delegated to Claude.')
  observed.ids = ids
  observed.delegateReply = ids.reply

  // The child's line in the parent's chat: its title alone, with Claude's mark, not Codex's.
  const line = browser.$('[data-slot="child-work-row"]')
  await line.waitForDisplayed({ timeout: 30000 })
  await until(async () => (await line.getText()).includes(title), "the line names the child's title")
  assert.ok(await line.$('[data-slot="provider-mark"][title="Claude"]').isExisting(), "the child's own mark")
  assert.equal(await line.$('[data-slot="provider-mark"][title="Codex"]').isExisting(), false)
  assert.doesNotMatch(await line.getText(), /\bTask\b/, 'no kind before the title')

  // The child asks; the parent waits for the user and shows the child's own Request.
  const card = await awaitChildApproval(app, ids)
  await awaitRequestNotice(app)
  await until(async () => /awaiting approval/.test(await line.getText()), 'the line waits for approval')
  observed.lineWaiting = await line.getText()
  observed.parentRowWaiting = await rowState(app, ids.parent)
  assert.equal(observed.parentRowWaiting, 'needs-approval', "the parent's row waits on the child's Request")
  assert.ok(!(await sidebarRows(app)).includes(ids.child), 'the child is not in the sidebar')
  assert.equal(await exists(join(app.workspace, 'approved.txt')), false, 'nothing written before the answer')
  // The driver scrolls the line into view when the followed end hides it: that is the reader
  // scrolling up, which releases following until the view reaches the end again (GEN-69).
  observed.scrollBeforeLine = await historyScroll(app)
  await line.$('button').click()
  // Re-queried each time: the detail re-mounts when the child settles.
  const panel = () => browser.$('[data-slot="child-work-panel"]')
  await panel().waitForDisplayed()
  const metadata = panel().$('dl')
  await metadata.waitForDisplayed()
  observed.childModelAndEffort = []
  for (const field of await metadata.$$('dd')) observed.childModelAndEffort.push(await field.getText())
  assert.deepEqual(observed.childModelAndEffort, ['Haiku 5.5', 'High'])
  observed.scrollAfterLine = await historyScroll(app)
  await shot(app, 'delegation-child-approval', { extraRegions })

  // Answered from the parent, the answer is the child's own; the child finishes and its result
  // reaches the parent once, in a delivery Turn that opens with the child's end line.
  await card.$('button[aria-label="Allow once"]').click()
  await until(
    async () =>
      (await turns(app)).length === 3 && (await (await turns(app))[2].getAttribute('data-turn-status')) === 'completed',
    'the delivery Turn completed in the parent',
    30000
  )
  observed.scrollAfterDelivery = await historyScroll(app)
  assert.equal(await exists(join(app.workspace, 'approved.txt')), true, 'the child wrote its file once allowed')
  const delivered = await deliveries(app)
  observed.deliveryInput = delivered.map((entry) => inputText(entry.input))
  assert.equal(delivered.length, 1, 'the result reached the parent once')
  assert.match(
    observed.deliveryInput[0],
    new RegExp(`Delegated task ${ids.task} \\(${title}\\) \\[completed\\]:`),
    'the delivery names the task and how it ended'
  )
  // The notice's Turn opens with what the child asked, not a message of the user's.
  const noticeTurn = (await turns(app))[1]
  assert.equal(await noticeTurn.$('[data-slot="user-message"]').isExisting(), false, 'no user message bubble')
  observed.askedLine = await noticeTurn.$('[data-slot="child-work-end-line"]').getText()
  assert.match(observed.askedLine, new RegExp(`${title} asked for approval`))
  assert.doesNotMatch(await noticeTurn.getText(), /task_status|request_id/, 'and no ids')
  const endLines = await (await turns(app))[2].$$('[data-slot="child-work-end-line"]')
  assert.equal(endLines.length, 1, 'one end line opens the delivery Turn')
  observed.endLine = await endLines[0].getText()
  assert.match(observed.endLine, new RegExp(title))
  assert.ok(await endLines[0].$('[data-slot="provider-mark"][title="Claude"]').isExisting())
  assert.ok(!(await sidebarRows(app)).includes(ids.child), 'the settled child stays off the sidebar')
  // The settled parent Turn folds its work, line included; its detail stays open beside it.
  const panelText = () =>
    app.browser.execute(() => document.querySelector('[data-slot="child-work-panel"]')?.textContent ?? '')
  await until(async () => /done/.test(await panelText()), 'the detail shows the settled child')
  observed.panelSettled = await panelText()
  await shot(app, 'delegation-delivered', { extraRegions })

  // Open Session goes to the child, still off the sidebar.
  await panel().$('button*=Open session').click()
  await until(
    async () => (await browser.$('[data-session-id]').getAttribute('data-session-id')) === ids.child,
    'Open Session selects the child'
  )
  observed.childView = await browser.$('[data-slot="app-panel"]').getText()
  assert.ok(!(await sidebarRows(app)).includes(ids.child), 'the opened child stays off the sidebar')
  await shot(app, 'delegation-child-opened')

  // Continue in the same child Session. Its original task report alone cannot
  // describe both exchanges when the parent reopens the detail.
  await app.send('Check the file a second time.')
  await browser.$('[aria-label="Approval request"]').waitForDisplayed({ timeout: 15000 })
  await app.choose('Decline')
  await until(
    async () =>
      (await turns(app)).length === 2 && (await (await turns(app))[1].getAttribute('data-turn-status')) === 'completed',
    'the child finishes its second Turn'
  )

  // Quit and relaunch: the result is neither lost nor delivered again.
  await app.close()
  await app.open()
  await app.selectSession(ids.parent, { expand: false })
  await until(async () => (await turns(app)).length === 3, 'the parent reopens with its three Turns')
  await stays(
    async () => (await turns(app)).length === 3 && (await deliveries(app)).length === 1,
    'no second delivery after the relaunch'
  )
  // The relaunch opened a new driver session.
  assert.equal((await (await turns(app))[2].$$('[data-slot="child-work-end-line"]')).length, 1)
  assert.ok(!(await sidebarRows(app)).includes(ids.child), 'the child stays off the sidebar after the relaunch')
  observed.afterRelaunch = { deliveries: (await deliveries(app)).length, turns: (await turns(app)).length }
  await app.capture('delegation-after-relaunch')
  await app.browser.$('[data-slot="child-work-end-line"] button').click()
  await until(
    async () => /Write approved\.txt.*Written.*Check the file a second time\..*Denied/s.test(await panelText()),
    'both child exchanges appear in order'
  )
  await app.capture('delegation-conversation')
}

/** What the app pushed into the parent's working Turn, as the provider received it. */
const pushes = async (app) =>
  (await app.journal())
    .filter((entry) => entry.stage === 'delegate-inject')
    .map((entry) => ({ active: entry.value.active, text: inputText(entry.value.items?.[0]?.content) }))

export async function delegationPushStates(app, { shot }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app
  await harnessReady(browser, 'Claude')
  const ids = await delegate(app, 'Have the fixture check delegated to Claude and keep working.')
  observed.ids = ids
  const endLines = () => browser.$$('[data-slot="child-work-end-line"]')
  const lineTexts = async () => {
    const texts = []
    for (const line of await endLines()) texts.push(await line.getText())
    return texts
  }
  const turnStatus = async () => (await turns(app))[0].getAttribute('data-turn-status')

  // The child reports on the way: its words reach the parent's agent inside the working Turn and
  // show as one line of the child's, not as a message of the user's.
  await until(async () => (await pushes(app)).length === 1, "the child's report was pushed to the provider", 30000)
  await until(async () => (await lineTexts()).length === 1, "the report's line shows in the working Turn", 30000)
  observed.reportPush = (await pushes(app))[0]
  assert.equal(observed.reportPush.active, true, 'the push arrived while the Turn worked')
  assert.ok(observed.reportPush.text.includes('A task you delegated sent you a message.'), observed.reportPush.text)
  assert.ok(
    observed.reportPush.text.includes(`Delegated task ${ids.task} (${title}) says:\n${report}`),
    observed.reportPush.text
  )
  observed.reportLine = (await lineTexts())[0]
  assert.ok(observed.reportLine.includes(title) && observed.reportLine.includes(`reported: ${report}`))
  assert.ok(await (await endLines())[0].$('[data-slot="provider-mark"][title="Claude"]').isExisting())
  assert.equal((await turns(app)).length, 1, 'no Turn of its own for the report')
  assert.equal(await turnStatus(), 'working')
  assert.equal((await browser.$$('[data-slot="user-message"]')).length, 1, "only the user's own message")
  const saved = inspect(app).history.sessions.find((session) => session.id === ids.parent)
  const call = saved.items.find((item) => item.work?.title === 'bytebite-code.delegate')
  assert.ok(call?.work.output.length > 512, 'the saved delegate result needed paging')
  assert.equal(JSON.parse(call.work.output).task_id, ids.task)
  assert.equal((await browser.$$('[data-slot="child-work-row"]')).length, 1)
  assert.equal((await browser.$$('[data-slot="tool-line"]')).length, 0, 'the child represents the delegate call')
  await shot(app, 'delegation-push-reported', { extraRegions })

  // The child ends: its result is pushed into the same Turn and shows as the child's end line.
  await app.gate('release-report')
  await until(async () => (await pushes(app)).length === 2, "the child's result was pushed to the provider", 30000)
  await until(async () => (await lineTexts()).length === 2, 'the end line follows in the working Turn', 30000)
  observed.resultPush = (await pushes(app))[1]
  assert.equal(observed.resultPush.active, true)
  assert.ok(
    observed.resultPush.text.includes(`Delegated task ${ids.task} (${title}) [completed]`),
    observed.resultPush.text
  )
  observed.linesWorking = await lineTexts()
  assert.ok(!observed.linesWorking[1].includes('reported'), 'the end line is not a report')
  assert.ok(observed.linesWorking[1].includes(title))
  assert.equal(await turnStatus(), 'working')
  await shot(app, 'delegation-push-working', { extraRegions })

  // The parent's Turn ends: no delivery Turn follows, and the settled Turn folds its work.
  await app.gate('finish-turn')
  await until(async () => (await turnStatus()) === 'completed', "the parent's Turn completed", 30000)
  await stays(
    async () => (await turns(app)).length === 1 && (await deliveries(app)).length === 0,
    'a pushed result is not delivered again'
  )
  observed.pushesAtEnd = (await pushes(app)).length
  assert.equal(observed.pushesAtEnd, 2, 'each was pushed once')
  await shot(app, 'delegation-push-folded', { extraRegions })
  const bar = browser.$('[data-slot="turn-line"][aria-expanded="false"]')
  if (await bar.isExisting()) await bar.click()
  await until(async () => (await lineTexts()).length === 2, 'the opened work keeps both lines')
  observed.linesSettled = await lineTexts()
  assert.equal((await browser.$$('[data-slot="tool-line"]')).length, 0, 'the call stays folded after settlement')
  await shot(app, 'delegation-push-opened', { extraRegions })
}

const invoke = async (app, command, args) => {
  const [value] = await app.browser.execute(
    async (command, args) => [await window.__TAURI_INTERNALS__.invoke(command, args)],
    command,
    args
  )
  return value
}
const archivedIds = async (app) =>
  (await invoke(app, 'read_archived_sessions', { query: { cursor: null, limit: null } })).sessions.map(
    (row) => row.sessionId
  )

async function archiveFromMenu(app, openMenu, id) {
  await openMenu(app, `[data-session-row-id="${id}"] button[aria-label^="Session actions: "]`)
  await app.browser.$('//*[@role="menuitem" and normalize-space(.)="Archive"]').click()
  const dialog = app.browser.$('[role="dialog"]')
  await dialog.waitForDisplayed({ timeout: 10000 })
  return dialog
}

export async function delegationArchiveStates(app, { shot, openMenu }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app
  await harnessReady(browser, 'Claude')

  // Archive when it ends: the parent waits, then archives when its task ends.
  const first = await delegate(app, 'Have the fixture check delegated to Claude.')
  observed.first = first
  await awaitChildApproval(app, first)
  await awaitRequestNotice(app)
  const dialog = await archiveFromMenu(app, openMenu, first.parent)
  const text = await dialog.getText()
  observed.dialog = text
  assert.match(text, /This Session has a delegated task running\./)
  assert.match(text, new RegExp(title))
  assert.match(text, /not sent/i, 'results are not sent either way')
  await until(
    () =>
      browser.execute(
        () => document.activeElement?.closest('[role="dialog"]') && document.activeElement.textContent.trim()
      ),
    'focus inside the dialog'
  )
  observed.focused = await browser.execute(() => document.activeElement?.textContent?.trim())
  assert.equal(observed.focused, 'Cancel', 'Cancel holds focus')
  await shot(app, 'delegation-archive-dialog', { keepFocus: true, extraRegions })
  await dialog.$('button=Archive when it ends').click()
  await dialog.waitForDisplayed({ reverse: true })
  const wait = browser.$('[data-slot="archive-wait"]')
  await wait.waitForDisplayed({ timeout: 10000 })
  observed.waitLine = await wait.getText()
  assert.match(observed.waitLine, /Archives when its delegated task ends\. New work here cancels it\./)
  assert.ok((await sidebarRows(app)).includes(first.parent), 'the parent stays while it waits')
  await shot(app, 'delegation-archive-waiting', { extraRegions })
  await (await childApproval(app, first.child)).$('button[aria-label="Allow once"]').click()
  await until(
    async () => (await archivedIds(app)).includes(first.parent),
    'the parent archived when its task ended',
    30000
  )
  await until(async () => !(await sidebarRows(app)).includes(first.parent), 'the archived parent leaves the sidebar')
  assert.equal((await deliveries(app)).length, 0, 'no result is delivered to an archived parent')
  await until(
    async () => (await sidebarRows(app)).includes(first.child),
    'the child is listed once its parent is archived'
  )
  observed.afterFirst = { rows: await sidebarRows(app), archived: await archivedIds(app) }
  await app.capture('delegation-archived-after-end')

  // Stop and archive: the running child is stopped and the parent archived at once.
  await app.newSession()
  const second = await delegate(app, 'Have the fixture check delegated to Claude again.')
  observed.second = second
  await awaitChildApproval(app, second)
  await awaitRequestNotice(app, 2)
  const again = await archiveFromMenu(app, openMenu, second.parent)
  await again.$('button=Stop and archive').click()
  await again.waitForDisplayed({ reverse: true })
  await until(async () => (await archivedIds(app)).includes(second.parent), 'Stop and archive archived the parent')
  await until(async () => (await sidebarRows(app)).includes(second.child), 'the stopped child is listed')
  await app.selectSession(second.child, { expand: false })
  await until(
    async () => (await (await turns(app)).at(-1).getAttribute('data-turn-status')) === 'interrupted',
    "the child's Turn was stopped"
  )
  const interrupts = (await app.records()).filter(
    (r) => r.direction === 'out' && r.message.type === 'control_request' && r.message.request?.subtype === 'interrupt'
  )
  observed.interrupts = interrupts.length
  assert.equal(interrupts.length, 1, 'one interrupt reached the second child')
  assert.equal((await deliveries(app)).length, 0, 'no result is delivered either way')
  await app.capture('delegation-stopped-and-archived')

  const archive = browser.$('section[aria-label="Archived sessions"]')
  const heading = archive.$('button[aria-label="Archived"]')
  assert.equal(await heading.getAttribute('aria-expanded'), 'false')
  await heading.click()
  await until(async () => (await archive.$$('[role="button"]')).length === 2, 'both archived parents appear')
  const newest = archive.$('[role="button"]')
  await shot(app, 'archived-sidebar')
  await newest.click()
  await until(async () => (await app.identity()).session === second.parent, 'archive opens newest parent read-only')
  await browser.$('button=Restore').waitForDisplayed()
  await newest.moveTo()
  await newest.$('button[aria-label^="Restore "]').click()
  await until(async () => (await sidebarRows(app)).includes(second.parent), 'restored parent is listed')
  assert.deepEqual(await archivedIds(app), [first.parent])
  assert.equal((await deliveries(app)).length, 0, 'restoring does not start a result delivery')
  const receipt = await invoke(app, 'dispatch', {
    command: { kind: 'deleteSession', commandId: randomUUID(), sessionId: first.parent, removeWorktree: false }
  })
  assert.ok(receipt.accepted, receipt.error)
  await until(async () => !(await sidebarRows(app)).includes(first.child), 'deleting the archive removes its child')
  assert.deepEqual(await archivedIds(app), [])
  assert.ok((await sidebarRows(app)).includes(second.parent), 'the restored family stays')
}

const pending = ['Pending fixture', 'Test app']
const delegationPairs = [
  ['delegation-child-approval', 'center', childWork, 'waitingForApproval'],
  ['delegation-delivered', 'center', childWork, 'delegatedChild'],
  ['delegation-delivered', 'center', childWork, 'deliveryStackedA'],
  ['delegation-delivered', 'childDetail', childWork, 'splitPanelSettled', 'childDetail']
]
const archivePairs = [
  // The dialog is portalled out of the fixture root; both sides are measured by the dialog itself.
  ['delegation-archive-dialog', 'profileDialog', delegatedArchive, 'dialogOneTaskA', 'profileDialog'],
  ['delegation-archive-waiting', 'center', delegatedArchive, 'waitingA']
]
const comparison = (pairs) => ({
  fixtures: pairs.map(([, , file, state]) => [file, state]),
  pairs: pairs.map(([app, region, file, state, designRegion = 'root']) => ({
    id: `${app}-${state}`,
    design: [shotName(file, state), designRegion],
    app: [app, region],
    labels: pending
  }))
})
// One fixture state holds the Turn working, folded and opened; each app capture sits beside it.
const pushPairs = ['reported', 'working', 'folded', 'opened'].map((state) => ({
  id: `delegation-push-${state}`,
  design: [shotName(childWork, 'eventLinesReceivedC'), 'root'],
  app: [`delegation-push-${state}`, 'center'],
  labels: pending
}))
export const delegationComparison = comparison(delegationPairs)
delegationComparison.pairs.push(
  {
    id: 'delegation-model-effort',
    design: [shotName(childWork, 'delegatedChild'), 'childDetailHeader'],
    app: ['delegation-child-approval', 'childDetailHeader'],
    labels: pending
  },
  {
    id: 'delegation-chat-row',
    design: [shotName(childWork, 'waitingForApproval'), 'childChatRow'],
    app: ['delegation-child-approval', 'childChatRow'],
    labels: pending
  }
)
export const delegationPushComparison = { fixtures: [[childWork, 'eventLinesReceivedC']], pairs: pushPairs }
export const delegationArchiveComparison = comparison(archivePairs)
