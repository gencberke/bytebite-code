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
}
