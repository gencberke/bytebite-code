import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { until, waitForPopoverControl } from './codex-app.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'

const inspector = '[role="dialog"][aria-label="Session details"]'
const taskRow = '[data-slot="background-task-row"]'
const taskLabel = (job) => `fixture background command ${job}`
const runningCount = (browser, count) =>
  browser.$(`button[aria-label="Session details, ${count} background task${count === 1 ? '' : 's'}"]`)

export async function backgroundTasksUi(app, capture) {
  const { browser, workspace } = app
  await writeFile(join(workspace, '.gitignore'), '.codex/\n')
  commitWorkspaceBaseline(workspace)
  await writeFile(join(workspace, 'task-notes.txt'), 'Workspace changes for the inspector\n')
  await app.setup()
  await app.send('Start two background commands and leave them running')
  const details = runningCount(browser, 2)
  await details.waitForDisplayed()
  await browser.$('button[aria-label="Stop the agent"]').click()
  await app.terminal('interrupted', { expand: false })
  await details.waitForDisplayed()
  assert.equal(await details.getText(), '2')

  const { session } = await app.identity()
  const rowState = browser.$(`[data-session-row-id="${session}"] [data-slot="session-state-icon"]`)
  await rowState.$('[data-slot="working-ring"]').waitForDisplayed()
  assert.match(await rowState.getProperty('textContent'), /Background tasks running/)

  await details.click()
  const popup = browser.$(inspector)
  await waitForPopoverControl(browser, popup)
  const workspaceSection = popup.$('section[aria-label="Workspace"]')
  await until(async () => (await workspaceSection.getText()).includes('native-workspace'), 'inspector shows Git branch')
  assert.ok((await workspaceSection.getText()).includes(basename(workspace)))
  await workspaceSection.$('button[aria-label="Open Changes, 1 file"]').waitForDisplayed()
  const model = await popup.$('section[aria-label="Model"]').getText()
  assert.match(model, /scripted(?: codex model|-model)/i)
  assert.match(model, /Context not reported yet/)
  const tasks = popup.$('section[aria-label="Background tasks"]')
  const showTask = (job) =>
    tasks.$(`button[aria-label^="${taskLabel(job)}, running "][aria-label$="Show in the conversation"]`)
  for (const job of ['job-1', 'job-2']) await showTask(job).waitForDisplayed()
  await capture('session-inspector-running', { keepFocus: true })

  await showTask('job-1').click()
  await popup.waitForDisplayed({ reverse: true })
  const focusedTask = await until(
    () =>
      browser.execute(() => {
        const focus = document.activeElement
        const row = focus?.closest('[data-slot="background-task-row"]')
        return (
          focus?.matches('button[aria-expanded]') &&
          row?.textContent.includes('fixture background command job-1') &&
          row.dataset.backgroundTaskId
        )
      }),
    'inspector focuses the selected task disclosure in the conversation'
  )
  const row = browser.$(`${taskRow}[data-background-task-id=${JSON.stringify(focusedTask)}]`)
  const disclosure = row.$('button[aria-expanded]')
  await disclosure.click()
  const command = row.$('pre')
  await command.waitForDisplayed()
  assert.equal(await command.getText(), taskLabel('job-1'))
  // The shared peer exposes its oversized output on end; the live read settles to a status.
  await until(
    async () =>
      /Output appears when this command finishes\.|No output yet\./.test(await row.$('[role="status"]').getText()),
    'running task output read settles'
  )
  await capture('background-task-row-expanded')

  const stop = row.$(`button[aria-label="Stop ${taskLabel('job-1')}"]`)
  await stop.moveTo()
  await stop.click()
  const remaining = runningCount(browser, 1)
  await remaining.waitForDisplayed()
  assert.equal(await remaining.getText(), '1')
  const end = browser.$('[data-slot="background-task-end-line"]')
  await end.waitForDisplayed()
  assert.match(await end.getText(), /fixture background command job-1 stopped by you/)
  assert.equal(await browser.$(`${taskRow} button[aria-label="Stop ${taskLabel('job-1')}"]`).isExisting(), false)
  const sibling = browser.$(`${taskRow} button[aria-label="Stop ${taskLabel('job-2')}"]`)
  assert.equal(await sibling.isExisting(), true)
  await until(
    () =>
      browser.execute(
        (selector) => {
          const row = document.querySelector(selector)?.closest('[data-slot="background-task-row"]')
          return [...(row?.querySelectorAll('button[aria-expanded] span') ?? [])].some(
            (part) => part.textContent === 'running'
          )
        },
        `${taskRow} button[aria-label="Stop ${taskLabel('job-2')}"]`
      ),
    'sibling task still reports running'
  )
  assert.equal(await app.state(), 'interrupted')
  await end.scrollIntoView({ block: 'center' })
  await capture('background-task-stopped')

  await end.$('button[aria-expanded="false"]').click()
  const displayedOutput = await until(
    () =>
      browser.execute(() => {
        const blocks = document.querySelectorAll('[data-slot="background-task-end-line"] pre')
        const text = [...blocks].find((block) => block.textContent.endsWith(' finished in Codex'))?.textContent
        if (!text) return false
        const boundary = text.indexOf('\n')
        return { notice: text.slice(0, boundary), bytes: new TextEncoder().encode(text.slice(boundary + 1)).length }
      }),
    'bounded final task output appears in the expanded end line'
  )
  assert.match(displayedOutput.notice, /^\[Output truncated: [1-9]\d* bytes dropped\]$/)
  assert.ok(displayedOutput.bytes <= 256 * 1024)
  app.result.assertions.push(
    'Turn Stop preserved both commands. Session details shows the workspace, Git changes, model, context and both tasks; selecting a task focuses its conversation row. Stopping that task from the row keeps its sibling running and exposes the bounded final output.'
  )

  await app.newSession()
  await app.setup()
  await app.send('Finish the first command before completing the Turn')
  await runningCount(browser, 2).waitForDisplayed()
  const start = (await app.records()).findLast(({ message }) => message.method === 'turn/start')
  const thread = start.message.params.threadId
  await app.gate(`finish-task-${thread}`)
  await runningCount(browser, 1).waitForDisplayed()
  await app.gate(`complete-${thread}`)
  await app.terminal('completed', { expand: false })
  await browser.$(`${taskRow} button[aria-label="Stop ${taskLabel('job-2')}"]`).waitForExist()
  assert.equal(await browser.$('[data-slot="background-task-end-line"]').isExisting(), false)
  const folded = await browser.$('[data-slot="session-turn"]').getText()
  assert.doesNotMatch(folded, /job-1/)
  assert.match(folded, /One command finished\. The other is still running\./)
  await capture('background-task-folded')
  await app.expandWork()
  const finished = browser.$(`[data-slot="turn-work"] ${taskRow}`)
  await finished.waitForDisplayed()
  assert.match(await finished.getText(), /job-1\s*exit 0/)
  await capture('background-task-in-work')
  const preview = (await app.identity()).session
  const toggle = browser.$('button[aria-label="Activity view"]')
  if ((await toggle.getAttribute('aria-pressed')) !== 'true') await toggle.click()
  const mark = (section) =>
    browser.$(
      `[data-slot="session-section"][aria-label="${section}"] [data-session-row-id="${preview}"] [data-slot="session-state-icon"]`
    )
  await mark('Done').waitForExist()
  assert.equal(await mark('Done').getProperty('textContent'), 'Done')
  await capture('preview-done')
  await browser.waitUntil(
    async () => {
      const today = mark('Today')
      return (await today.isExisting()) && (await today.getProperty('textContent')) === 'Background tasks running'
    },
    {
      timeout: 40000,
      interval: 500,
      timeoutMsg: 'the card moves from Done to Today with its still-running command'
    }
  )
  await capture('preview-background')
  app.result.assertions.push(
    'A command that finished during its Turn folds into the work with its exit code. Its running sibling stays above the composer. The card moves from Done to Today as the background ring returns.'
  )
}

/** Real paging through SQLite and WebKit while the originating runtime still owns both tasks. */
export async function pagedBackgroundTask(app, capture) {
  const { browser } = app
  await app.setup()
  await app.send('Leave two commands running')
  await runningCount(browser, 2).waitForDisplayed()
  await browser.$('button[aria-label="Stop the agent"]').click()
  await app.terminal('interrupted', { expand: false })
  const { turn, session } = await app.identity()
  const latest = () =>
    browser.execute(() => {
      const row = [...document.querySelectorAll('[data-turn-id]')].at(-1)
      return { id: row?.dataset.turnId, status: row?.dataset.turnStatus }
    })
  for (let index = 0; index < 8; index++) {
    const previous = await latest()
    // The multiplexed peer completes these follow-ups immediately without ending its terminals.
    await app.send(`A background task history fixture, entry ${index + 1}\n${'A line in the later turn.\n'.repeat(8)}`)
    await until(async () => {
      const row = await latest()
      return row.id && row.id !== previous.id && row.status === 'completed'
    }, 'the scripted follow-up has settled')
  }
  await app.newSession()
  await app.selectSession(session, { expand: false })
  const origin = browser.$(`[data-turn-id=${JSON.stringify(turn)}]`)
  await origin.waitForExist({ reverse: true })
  await runningCount(browser, 2).click()
  const popup = browser.$(inspector)
  await waitForPopoverControl(browser, popup)
  const action = popup.$(
    `button[aria-label^="${taskLabel('job-1')}, running "][aria-label$="Show in the conversation"]`
  )
  await action.waitForDisplayed()
  await capture('task-before-history-jump', { keepFocus: true })
  await action.click()
  await until(
    () =>
      browser.execute((turnId) => {
        const button = document.activeElement
        const row = button?.closest('[data-background-task-id]')
        return (
          button?.matches('button[aria-expanded]') &&
          row?.textContent.includes('fixture background command job-1') &&
          row.closest('[data-turn-id]')?.dataset.turnId === turnId
        )
      }, turn),
    'an off-window task loads and receives keyboard focus'
  )
  await capture('task-after-history-jump', { keepFocus: true })
  app.result.assertions.push(
    'After eight later Turns, a task whose originating Turn was absent from the DOM loads from saved history and receives keyboard focus.'
  )
}
