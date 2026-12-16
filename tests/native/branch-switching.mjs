import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until, waitForPopoverControl } from './codex-app.mjs'

const base = 'native-workspace'
const feature = 'feature-switch'
const created = 'scripted-created'
const marker = 'branch-marker.txt'

// Git here only prepares and reads this scenario's disposable workspace; the app does every switch.
function git(workspace, ...args) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.toUpperCase().startsWith('GIT_')))
  return execFileSync(
    'git',
    [
      '-C',
      workspace,
      '-c',
      'core.hooksPath=/dev/null',
      '-c',
      'commit.gpgSign=false',
      '-c',
      'user.name=ByteBite Code native fixture',
      '-c',
      'user.email=test@example.invalid',
      ...args
    ],
    { env: { ...env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0' }, encoding: 'utf8' }
  ).trim()
}

const detailsSelector = '[role="dialog"][aria-label="Session details"]'
const option = (browser, value) => browser.$(`[role="option"][data-value=${JSON.stringify(value)}]`)

/** The open Session's details, opened if closed, and its branch label. */
async function checkoutLabel(app) {
  const { browser } = app
  const details = browser.$(detailsSelector)
  if (!(await details.isDisplayed().catch(() => false))) {
    await browser.$('button[aria-label^="Session details"]').click()
    await waitForPopoverControl(browser, details)
  }
  return details.$('[data-slot="composer-checkout"]')
}

async function openPicker(app) {
  const label = await checkoutLabel(app)
  await label.click()
  const search = app.browser.$('input[aria-label="Search branches"]')
  await waitForPopoverControl(app.browser, search)
  return search
}

async function showsBranch(app, branch) {
  await until(
    async () => (await (await checkoutLabel(app)).getText()).trim() === branch,
    `details label shows ${branch}`
  )
}

/**
 * Branch switching from an idle Session's details in a real disposable repository (branch-switching
 * spec, Acceptance): switch to an existing branch, create one from HEAD, and a switch Git refuses.
 */
export async function branchSwitching(app) {
  const { browser, workspace } = app
  await writeFile(join(workspace, '.gitignore'), '.codex/\n')
  git(workspace, 'init', '-q', '-b', base)
  git(workspace, 'add', '.')
  git(workspace, 'commit', '-qm', 'Native disposable baseline')
  git(workspace, 'checkout', '-q', '-b', feature)
  await writeFile(join(workspace, marker), 'feature content\n')
  git(workspace, 'add', marker)
  git(workspace, 'commit', '-qm', 'Feature marker')
  git(workspace, 'checkout', '-q', base)
  const featureHead = git(workspace, 'rev-parse', feature)

  // An idle Session bound to the repository: one Turn, stopped.
  await app.setup()
  await app.send('Work in this repository, then stop')
  await app.partial()
  await browser.$('button[aria-label="Stop the agent"]').click()
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await browser.$('button[aria-label="Send"]').waitForDisplayed()

  await showsBranch(app, base)
  await openPicker(app)
  await option(browser, `branch:${base}`).waitForDisplayed()
  await app.capture('branch-picker-open')
  await option(browser, `branch:${feature}`).click()
  await until(() => git(workspace, 'branch', '--show-current') === feature, `Git HEAD on ${feature}`)
  assert.equal(git(workspace, 'rev-parse', 'HEAD'), featureHead)
  assert.match(
    await readFile(join(workspace, marker), 'utf8'),
    /^feature content\r?\n$/,
    'the worktree follows the switch'
  )
  await browser.$('input[aria-label="Search branches"]').waitForExist({ reverse: true })
  await showsBranch(app, feature)
  app.result.assertions.push(`Picking ${feature} in the idle Session's details checked it out and the label followed`)

  const search = await openPicker(app)
  await search.setValue(created)
  await option(browser, 'create-branch').click()
  await until(() => git(workspace, 'branch', '--show-current') === created, `Git HEAD on created ${created}`)
  assert.equal(git(workspace, 'rev-parse', 'HEAD'), featureHead, 'the new branch starts at the previous HEAD')
  await search.waitForExist({ reverse: true })
  await showsBranch(app, created)
  await openPicker(app)
  for (const branch of [base, feature, created]) await option(browser, `branch:${branch}`).waitForDisplayed()
  await browser.keys('Escape')
  await browser.$('input[aria-label="Search branches"]').waitForExist({ reverse: true })
  app.result.assertions.push(
    `Typing ${created} and choosing Create branch made it from HEAD, switched to it and listed it`
  )

  // A local edit to a file the target branch lacks: Git refuses and the checkout stays put.
  await writeFile(join(workspace, marker), 'uncommitted edit\n')
  await openPicker(app)
  await option(browser, `branch:${base}`).click()
  const alert = browser.$('[data-slot="popover-content"] [role="alert"]')
  await alert.waitForDisplayed({ timeout: 15000 })
  assert.ok((await alert.getText()).trim(), 'the picker says why the switch was refused')
  await app.capture('branch-picker-refused')
  assert.equal(git(workspace, 'branch', '--show-current'), created)
  assert.equal(
    await readFile(join(workspace, marker), 'utf8'),
    'uncommitted edit\n',
    'the refused switch kept the edit'
  )
  await browser.keys('Escape')
  await showsBranch(app, created)
  app.result.assertions.push(
    'A switch Git refused over a local edit showed its reason in the picker, left HEAD and the edit as they were, and the label kept the actual branch'
  )
  git(workspace, 'checkout', '-q', '--', marker)
}
