import assert from 'node:assert/strict'
import { throwIfUnverified } from './platform-limits.mjs'
import { mkdir, mkdtemp, readFile, readdir, realpath, rename as renameFile, rm, writeFile } from 'node:fs/promises'
import { basename, join, sep } from 'node:path'
import { tmpdir } from 'node:os'
import { DatabaseSync } from 'node:sqlite'
import { randomUUID } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { CodexApp, exists, until } from './codex-app.mjs'
import { browserFiles } from './attachments.mjs'
import { ClaudeApp } from './claude-app.mjs'
import { assertCodexTeardown, inspect, passiveStartup, currentHistorySchema } from './durable-history.mjs'

const dbPath = (app) => join(app.dataDir, 'history.sqlite3')
const sessions = (app) => inspect(app).history.sessions
const managedCaptures = [
  ['picker', '[data-slot="popover-content"]', 'new-session/new-session', 'managedPickerOpen'],
  ['workspace', '[data-slot="workspace-session"]', 'session-list/workspace-session', 'managed']
]
function projects(app) {
  const db = new DatabaseSync(dbPath(app), { readOnly: true })
  try {
    return db
      .prepare('SELECT payload FROM projects ORDER BY position')
      .all()
      .map((row) => JSON.parse(row.payload))
  } finally {
    db.close()
  }
}
async function saved(app, name) {
  const value = { ...inspect(app), projects: projects(app), traffic: await app.records() }
  await writeFile(join(app.output, `${name}.json`), JSON.stringify(value, null, 2))
  return value
}
async function files(path, prefix = '') {
  const entries = await readdir(join(path, prefix), { withFileTypes: true })
  const values = []
  for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    const relative = join(prefix, entry.name)
    if (entry.isDirectory()) values.push(...(await files(path, relative)))
    else if (entry.isFile()) values.push([relative, (await readFile(join(path, relative))).toString('base64')])
  }
  return values
}
async function folder() {
  const path = await realpath(await mkdtemp(join(tmpdir(), 'bytebite-code-project-')))
  await writeFile(join(path, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  return path
}
// Manual mode asks a human operator to interact with the actual NSOpenPanel.
// Without it the real bridge exercises connected logic but cannot establish UI acceptance.
async function add(app, path) {
  if (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1') {
    const receipt = await dispatch(app, { kind: 'addProject', commandId: randomUUID(), folder: path })
    assert.equal(receipt.accepted, true)
    return until(() => projects(app).find((p) => p.root === path), 'Project added')
  }
  const requestPath = process.env.BYTEBITE_CODE_PICKER_REQUEST
  const responsePath = process.env.BYTEBITE_CODE_PICKER_RESPONSE
  const bundlePath = process.env.BYTEBITE_CODE_PICKER_BUNDLE
  if (!requestPath || !responsePath || !bundlePath) throw new Error('Manual picker staging paths are missing')
  await app.browser.$('nav[aria-label="Sidebar"]').$('button*=New session').click()
  await app.browser.$('[data-slot="headline-project"]').click()
  await app.browser.$('[role="option"]*=Add project').click()
  const request = { requestId: randomUUID(), case: app.id, folder: path, bundlePath, status: 'pending' }
  const temporary = `${requestPath}.${request.requestId}.tmp`
  await writeFile(temporary, JSON.stringify(request, null, 2))
  await renameFile(temporary, requestPath)
  const evidence = join(app.output, `picker-${request.requestId}.json`)
  await writeFile(evidence, JSON.stringify({ request }, null, 2))
  const response = await until(
    async () => {
      try {
        const value = JSON.parse(await readFile(responsePath, 'utf8'))
        return value.requestId === request.requestId && value.status === 'applied' ? value : undefined
      } catch (error) {
        if (error.code === 'ENOENT' || error instanceof SyntaxError) return undefined
        throw error
      }
    },
    `manual native folder selection ${request.requestId}`,
    180000
  )
  const project = await until(() => projects(app).find((p) => p.root === path), 'Project persisted after picker', 15000)
  await until(
    async () => (await app.browser.$('[data-slot="headline-project"]').getText()).includes(project.name),
    'chosen Project selected',
    45000
  )
  app.result.pickerRequests ??= []
  app.result.pickerRequests.push({ request, response, projectId: project.id })
  await writeFile(evidence, JSON.stringify({ request, response, projectId: project.id }, null, 2))
  return project
}
async function chooseMenu(app, label) {
  await app.browser.$('[role="menu"][data-state="open"]').waitForDisplayed()
  if (label === 'Rename') {
    // The driver focuses clicked nodes after their handler; that would blur a
    // newly opened editor. Use the menu's existing keyboard activation instead.
    await app.browser.keys('Home')
    await until(
      () =>
        app.browser.execute(
          () =>
            document.activeElement?.getAttribute('role') === 'menuitem' &&
            document.activeElement.textContent?.trim() === 'Rename'
        ),
      'Rename focused'
    )
    await app.browser.keys('Enter')
  } else {
    await app.browser.$(`//*[@role="menuitem" and normalize-space(.)="${label}"]`).click()
  }
  await until(async () => !(await app.browser.$('[role="menu"]').isExisting()), 'menu closed')
}
async function projectAction(app, project, action) {
  await app.browser.$(`[data-project-id="${project.id}"] button[aria-label="Project actions: ${project.name}"]`).click()
  await app.browser.keys('ArrowDown')
  await chooseMenu(app, action)
}
export async function sessionAction(app, id, title, action) {
  await app.browser.$(`[data-session-row-id="${id}"] button[aria-label="Session actions: ${title}"]`).click()
  await app.browser.keys('ArrowDown')
  await chooseMenu(app, action)
}
async function rename(app, selector, value) {
  const input = app.browser.$(selector)
  await input.waitForDisplayed()
  await input.setValue(value)
  await app.browser.keys('Enter')
}
async function setupTarget(app) {
  await until(
    async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'target ready',
    45000
  )
}
async function create(app, text) {
  await setupTarget(app)
  await app.send(text)
  const id = (await app.identity()).session
  await app.gate('continue')
  await app.terminal('completed')
  return id
}
async function draftProject(app, p) {
  await app.browser.$(`button[aria-label="New session in ${p.name}"]`).click()
  await until(
    async () =>
      !(await app.browser.$('[data-session-id]').isExisting()) &&
      (await app.browser.$('[data-slot="headline-project"]').getText()).includes(p.name),
    'Project draft visible'
  )
}
async function follow(app, text, count) {
  const input = app.browser.$('textarea[aria-label="Message"]')
  await until(async () => !(await input.getProperty('readOnly')), 'follow-up ready')
  await input.setValue(text)
  await app.browser.$('button[aria-label="Send"]').click()
  await until(async () => (await app.browser.$$('[data-turn-status]')).length === count, `${count} Turns`)
  await until(
    async () =>
      (await app.browser.$$('[data-turn-status]'))
        .at(-1)
        .getAttribute('data-turn-status')
        .then((s) => s === 'completed'),
    'follow-up completed'
  )
}
async function detail(app, id, expected) {
  await app.selectSession(id)
  assert.deepEqual((await app.identity()).items.toSorted(), expected.items.map((item) => item.id).sort())
  for (const item of expected.items.filter((item) => item.kind === 'assistantMessage' && item.text))
    assert.ok((await app.text()).includes(item.text))
}
async function dispatch(app, command) {
  return (
    await app.browser.execute(
      async (value) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command: value })],
      command
    )
  )[0]
}

async function managedCapture(app, name, selector, prefix = 'app') {
  const { browser } = app
  for (const theme of ['light', 'dark']) {
    await browser.$(selector).waitForDisplayed()
    const bounds = await browser.execute(
      (dark, target) => {
        document.documentElement.classList.toggle('dark', dark)
        document.documentElement.dataset.motion = 'reduced'
        const { x, y, width, height } = document.querySelector(target).getBoundingClientRect()
        return { rect: { x, y, width, height }, viewport: { width: innerWidth, height: innerHeight } }
      },
      theme === 'dark',
      selector
    )
    const file = `${prefix}-${name}-${theme}`
    app.result.captures ??= {}
    app.result.captures[`${file}.png`] = bounds
    await app.capture(file)
  }
}

async function managedLaunch(app) {
  const { browser } = app
  const project = () => browser.$('[data-slot="headline-project"]')
  const managed = () => browser.$('[role="option"]*=Without a project')
  const scratch = join(app.dataDir, 'scratch')
  const message = 'First managed workspace'
  const followUp = 'Continue in the same managed workspace'
  const readyToSend = () =>
    until(
      async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'managed target ready',
      45000
    )
  await readyToSend()
  assert.equal(await project().getText(), 'without a project')
  await project().click()
  await managed().waitForDisplayed()
  await managedCapture(app, ...managedCaptures[0].slice(0, 2))
  await managed().click()
  await until(async () => (await project().getAttribute('aria-expanded')) === 'false', 'Project picker closed')
  await readyToSend()
  assert.equal(await browser.$('button=Connection details').isExisting(), false)
  if (await exists(scratch)) assert.deepEqual(await readdir(scratch), [], 'workspace allocation waits for first send')

  await app.gate('continue')
  await app.send(message)
  await app.terminal('completed')
  const firstId = (await app.identity()).session
  const first = sessions(app).find((session) => session.id === firstId)
  assert.equal(first.projectId, null)
  assert.equal(await realpath(first.workspace), first.workspace)
  assert.equal(first.workspace.startsWith(`${scratch}${sep}`), true)
  const notice = browser.$('[data-slot="workspace-session"]')
  assert.equal(await notice.getText(), first.workspace)
  await managedCapture(app, ...managedCaptures[1].slice(0, 2))

  await app.newSession()
  assert.equal(await project().getText(), 'without a project')
  await readyToSend()
  await project().click()
  await managed().waitForDisplayed()
  const groups = await browser.$$('[cmdk-group-heading]').map((heading) => heading.getText())
  assert.ok(!groups.includes('Recent folders'))
  await managed().click()
  await readyToSend()
  await app.send('Second managed workspace')
  await app.terminal('completed')
  const secondId = (await app.identity()).session
  const second = sessions(app).find((session) => session.id === secondId)
  assert.equal(second.projectId, null)
  assert.notEqual(second.workspace, first.workspace)
  assert.equal(second.workspace.startsWith(`${scratch}${sep}`), true)
  for (const id of [firstId, secondId])
    assert.equal(await browser.$(`section[aria-label="Recents"] [data-session-row-id="${id}"]`).isExisting(), true)
  // GEN-373: the heading folds the group without switching the open Session.
  const recents = browser.$('section[aria-label="Recents"]')
  await recents.$('button[aria-expanded="true"]').click()
  await until(async () => !(await recents.$('[data-session-row-id]').isExisting()), 'Recents folded')
  await app.capture('recents-folded')
  assert.equal((await app.identity()).session, secondId)
  await recents.$('button[aria-expanded="false"]').click()
  await until(async () => (await recents.$$('[data-session-row-id]').length) === 2, 'Recents unfolded')
  const before = await saved(app, 'before-relaunch')
  await app.close()
  await app.open()
  const checked = await passiveStartup(
    app,
    before.traffic,
    before.history.sessions.map((session) => session.providerConversationReference)
  )
  for (const session of before.history.sessions) await detail(app, session.id, session)
  assert.deepEqual(await app.records(), checked)
  await app.selectSession(firstId)
  await follow(app, followUp, 2)
  const resumed = sessions(app).find((session) => session.id === firstId)
  assert.equal(resumed.workspace, first.workspace)
  assert.equal(resumed.providerConversationReference, first.providerConversationReference)
  const rpc = (await app.records()).slice(checked.length).filter((record) => record.direction === 'out')
  assert.equal(
    rpc.some((record) => record.message.method === 'thread/start'),
    false
  )
  const resume = rpc.find((record) => record.message.method === 'thread/resume')?.message.params
  assert.equal(resume?.cwd, first.workspace)
  assert.equal(resume?.threadId, first.providerConversationReference)
  await saved(app, 'after-relaunch')

  const origin = await app.browser.getUrl()
  try {
    for (const [name, selector, file, state] of managedCaptures) {
      await app.browser.url(
        new URL(`/fixtures.html?file=components/${file}&state=${state}&bare=1&motion=reduced`, origin).href
      )
      await app.browser.$('[data-fixture-root]').waitForExist()
      await managedCapture(app, name, selector, 'fixture')
    }
  } finally {
    await app.browser.url(origin)
    await app.browser.$('[data-engine-ready="true"]').waitForExist()
  }
  app.result.assertions.push(
    'Managed launch is ready without the folder chooser and creates no workspace until the first message',
    'Two projectless Sessions have separate app-managed folders and appear under Recents',
    'Both histories survive relaunch and the follow-up resumes the original Codex conversation in its original folder',
    'Light and dark fixture and app captures cover the picker and saved workspace notice'
  )
}

// GEN-74: a disposable Git repository whose checkout the New session draft targets.
const git = (cwd, ...args) => execFileSync('git', ['-C', cwd, ...args], { encoding: 'utf8' }).trim()
async function gitRepository() {
  const path = await realpath(await mkdtemp(join(tmpdir(), 'bytebite-code-worktree-repo-')))
  git(path, 'init', '--quiet', '--initial-branch=main')
  git(path, 'config', 'user.email', 'acceptance@example.invalid')
  git(path, 'config', 'user.name', 'Acceptance')
  await writeFile(join(path, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  await mkdir(join(path, '.codex'), { recursive: true })
  await writeFile(join(path, '.git', 'info', 'exclude'), '.codex/\n')
  git(path, 'add', 'fixture.txt')
  git(path, 'commit', '--quiet', '-m', 'Fixture')
  return path
}
const workspaceMenu = (app) => app.browser.$('[data-slot="headline-workspace"]')
async function openWorkspaceMenu(app) {
  // The embedded driver's click sends no pointerdown, which a Radix menu opens on; the
  // keyboard opens it from the focused trigger, as `sessionAction` does.
  await workspaceMenu(app).click()
  await app.browser.keys('ArrowDown')
  await app.browser.$('[role="menu"][data-state="open"]').waitForDisplayed()
}
async function provisionedCwd(app, before) {
  const started = (await app.records())
    .slice(before.length)
    .filter((record) => record.direction === 'out' && record.message.method === 'thread/start')
  assert.equal(started.length, 1, 'one provider conversation starts')
  return started[0].message.params.cwd
}

async function sessionWorktrees(app) {
  const repo = app.workspace
  const linked = `${repo}-review`
  git(repo, 'worktree', 'add', '--quiet', '-b', 'review', linked)
  await setupTarget(app)

  // New worktree: chosen in the headline, made on the first Send, and the provider works there.
  assert.equal(await workspaceMenu(app).getText(), 'main')
  await openWorkspaceMenu(app)
  await managedCapture(app, 'workspace-menu', '[role="menu"][data-state="open"]')
  await app.browser.$('//*[@role="menuitem" and starts-with(normalize-space(.), "New worktree")]').click()
  await until(async () => (await workspaceMenu(app).getText()) === 'a new worktree from main', 'new worktree chosen')
  await app.browser.keys('Escape')
  await until(async () => !(await app.browser.$('[role="menu"]').isExisting()), 'menu closed')
  assert.match(await app.browser.$('[data-slot="new-session"] h1').getText(), /using a new worktree from main\?$/)
  let traffic = await app.records()
  await app.gate('continue')
  await app.send('Work in a new worktree')
  await app.terminal('completed')
  const createdId = (await app.identity()).session
  const created = sessions(app).find((session) => session.id === createdId)
  assert.equal(created.worktree?.state, 'ready')
  assert.equal(created.worktree.provenance.kind, 'created')
  assert.match(created.worktree.provenance.branch, /^bytebite\/[0-9a-f]{8}$/)
  assert.equal(created.workspace, created.worktree.path)
  assert.equal(await provisionedCwd(app, traffic), created.worktree.path)
  assert.equal(git(created.worktree.path, 'branch', '--show-current'), created.worktree.provenance.branch)
  assert.equal(git(repo, 'branch', '--show-current'), 'main', 'the project checkout keeps its branch')
  await app.browser.$('button[aria-label^="Session details"]').click()
  const details = app.browser.$('[role="dialog"][aria-label="Session details"]')
  await details.waitForDisplayed()
  assert.ok((await details.getText()).includes(created.worktree.name), 'Session details name the worktree')
  await managedCapture(app, 'session-details', '[role="dialog"][aria-label="Session details"]')
  await app.browser.keys('Escape')
  await until(async () => !(await details.isExisting()), 'Session details closed')

  // Existing worktree: listed in the menu, used as it is.
  await app.newSession()
  await setupTarget(app)
  await openWorkspaceMenu(app)
  const existing = app.browser.$(
    `//*[@role="menuitemradio" and starts-with(normalize-space(.), "${basename(linked)}")]`
  )
  await existing.waitForDisplayed()
  await existing.click()
  await until(async () => (await workspaceMenu(app).getText()) === basename(linked), 'existing worktree chosen')
  await setupTarget(app)
  traffic = await app.records()
  await app.gate('continue')
  await app.send('Work in the review worktree')
  await app.terminal('completed')
  const reusedId = (await app.identity()).session
  const reused = sessions(app).find((session) => session.id === reusedId)
  assert.equal(reused.worktree?.provenance.kind, 'reused')
  assert.equal(await provisionedCwd(app, traffic), linked)
  await saved(app, 'both-worktrees')

  // Deleting without removal keeps the folder and branch.
  await sessionAction(app, reusedId, reused.title, 'Delete…')
  const keepDialog = app.browser.$('[role="dialog"]')
  await keepDialog.$('[role="checkbox"]').waitForDisplayed()
  assert.equal(await keepDialog.$('[role="checkbox"]').getAttribute('aria-checked'), 'false')
  await keepDialog.$('button=Delete').click()
  await until(() => !sessions(app).some((session) => session.id === reusedId), 'reused Session deleted')
  assert.ok(await exists(linked), 'a worktree kept on delete stays')

  // Deleting with removal: the dialog counts what is lost; the folder goes and the branch stays.
  await writeFile(join(created.worktree.path, 'notes.txt'), 'scratch\n')
  await sessionAction(app, createdId, created.title, 'Delete…')
  const dialog = app.browser.$('[role="dialog"]')
  await dialog.$('[role="checkbox"]').waitForDisplayed()
  await managedCapture(app, 'delete-dialog', '[role="dialog"]')
  await dialog.$('[role="checkbox"]').click()
  // The scripted Turn left its own file there too; the dialog counts what Git reports.
  const status = git(created.worktree.path, 'status', '--porcelain', '--untracked-files=all').split('\n')
  const untracked = status.filter((line) => line.startsWith('??')).length
  assert.ok(untracked >= 1 && status.every((line) => line.startsWith('??')), 'only untracked files')
  const loss = `${untracked} untracked ${untracked === 1 ? 'file' : 'files'} will be lost.`
  await until(async () => (await dialog.getText()).includes(loss), 'loss counted')
  await managedCapture(app, 'delete-dialog-remove', '[role="dialog"]')
  await dialog.$('button=Delete and remove worktree').click()
  await until(async () => !(await exists(created.worktree.path)), 'worktree removed', 30000)
  assert.equal(
    git(repo, 'branch', '--list', created.worktree.provenance.branch).replace('*', '').trim(),
    created.worktree.provenance.branch
  )
  assert.equal(git(repo, 'branch', '--show-current'), 'main')
  await saved(app, 'after-delete')
  app.result.assertions.push(
    'The headline chooses a new worktree; the first Send creates bytebite/<hex> at main and the provider starts there while the project checkout stays on main',
    'Session details name the worktree',
    'An existing linked worktree is listed and used as it is',
    'Delete keeps a worktree by default; with removal ticked the dialog counts the untracked files, the folder is removed and the branch stays'
  )
}

/**
 * GEN-74, explicit live only: one short Turn in a worktree the app creates, on
 * gpt-6-luna or Haiku 5.5 at medium (D-63), recording whether the provider asks
 * to trust the new folder or otherwise behaves unlike the main checkout.
 */
async function liveWorktreeTurn(app) {
  await app.setup()
  await openWorkspaceMenu(app)
  await app.browser.$('//*[@role="menuitem" and starts-with(normalize-space(.), "New worktree")]').click()
  await until(async () => (await workspaceMenu(app).getText()) === 'a new worktree from main', 'new worktree chosen')
  await app.browser.keys('Escape')
  await app.send('Reply with the single word ready. Do not use any tools.')
  const outcome = await until(
    async () => {
      if (await app.browser.$('[aria-label="Approval request"]').isExisting()) return 'approval'
      const state = await app.state()
      return ['completed', 'interrupted', 'failed'].includes(state) ? state : false
    },
    'live worktree Turn settles or asks',
    180000
  )
  const id = (await app.identity()).session
  const session = sessions(app).find((entry) => entry.id === id)
  app.result.worktree = session.worktree
  app.result.outcome = outcome
  app.result.approval = outcome === 'approval' ? await app.browser.$('[aria-label="Approval request"]').getText() : null
  app.result.finalText = await app.text()
  app.result.alerts = await app.browser.$$('[role="alert"]').map((element) => element.getText())
  await app.capture(`live-${outcome}`)
  if (outcome === 'approval') await app.browser.$('button[aria-label="Stop"]').click()
  assert.equal(session.worktree?.state, 'ready')
  assert.equal(session.workspace, session.worktree.path)
  app.result.assertions.push(
    `Live Turn in an app-created worktree: ${outcome}${outcome === 'approval' ? ' (a trust or permission request appeared)' : ''}`
  )
}

export async function runProjectsAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const results = []
  const failures = []
  const scenario = async (id, body, prepare) => {
    if (only && only !== id && !(only === 'PJMigration' && id.startsWith('PJMigration-'))) return
    const app = new CodexApp(service, binary, run, id, 'ordinary')
    try {
      await prepare?.(app)
      await app.run(body)
    } catch (error) {
      // Keep going: one failing case must not hide the state of the others.
      failures.push(`${id}: ${error.message}`)
    } finally {
      if (app.managedWorkspace) await rm(app.dataDir, { recursive: true, force: true })
      if (app.result.status === 'passed' && app.result.inputLimit) {
        app.result.status = 'unverified'
        await writeFile(join(app.output, 'result.json'), JSON.stringify(app.result, null, 2))
      }
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  const seed = async (app, conflict) => {
    await mkdir(app.dataDir, { recursive: true })
    const db = new DatabaseSync(dbPath(app))
    try {
      db.exec('PRAGMA foreign_keys=OFF')
      db.exec(await readFile('tests/fixtures/projects-and-sessions/mixed-v3.sql', 'utf8'))
      assert.deepEqual(db.prepare('PRAGMA foreign_key_check').all(), [])
      db.exec('PRAGMA foreign_keys=ON')
      if (conflict) db.exec('CREATE TABLE projects (conflicting_column TEXT)')
    } finally {
      db.close()
    }
    app.before = inspect(app)
    app.beforeBytes = await readFile(dbPath(app))
  }
  await scenario(
    'PJMigration-success',
    async (app) => {
      const checked = await passiveStartup(app, [])
      const after = await saved(app, 'migrated')
      assert.equal(after.schema, currentHistorySchema)
      assert.deepEqual(after.projects, [])
      // Mounting the screen now records its explicit new-draft selection.
      const oldReceiptIds = new Set(app.before.receipts.map((row) => row.command_id))
      const keptReceipts = after.receipts.filter((row) => oldReceiptIds.has(row.command_id))
      assert.deepEqual(
        keptReceipts.map(({ command_id, payload }) => ({ command_id, payload })),
        app.before.receipts.map(({ command_id, payload }) => ({ command_id, payload }))
      )
      // The paged-history schema adds the receipt's Session column from its payload.
      for (const row of keptReceipts) assert.equal(row.session_id, JSON.parse(row.payload).sessionId)
      const addedReceipts = after.receipts.filter((row) => !oldReceiptIds.has(row.command_id))
      assert.equal(addedReceipts.length, 1)
      assert.deepEqual(JSON.parse(addedReceipts[0].payload), {
        projectId: null,
        commandId: addedReceipts[0].command_id,
        accepted: true,
        sessionId: null,
        turnId: null,
        error: null
      })
      assert.equal(after.history.sessions.length, 2)
      for (const old of app.before.history.sessions) {
        const actual = after.history.sessions.find((s) => s.id === old.id)
        // Every v3 field survives unchanged; later schemas only add summary fields.
        const kept = Object.fromEntries(Object.keys(old).map((key) => [key, actual[key]]))
        assert.deepEqual(
          { ...kept, projectId: undefined, pinned: undefined, unread: undefined },
          { ...old, projectId: undefined, pinned: undefined, unread: undefined }
        )
        assert.deepEqual(
          Object.keys(actual)
            .filter((key) => !(key in old) && !['projectId', 'pinned', 'unread'].includes(key))
            .sort(),
          ['latestTurnPreview', 'nextWorkModes', 'pendingQuestions', 'providerConfigHome', 'queue']
        )
        assert.equal(actual.nextWorkModes, null)
        assert.equal(actual.pendingQuestions, 0)
        assert.deepEqual(actual.queue, { entries: [], paused: false, pauseReason: null })
        assert.equal(typeof actual.providerConfigHome, 'string')
        assert.equal(actual.projectId ?? null, null)
        assert.equal(actual.pinned ?? false, false)
        assert.equal(actual.unread ?? false, false)
        await detail(app, old.id, old)
      }
      assert.deepEqual(await app.records(), checked)
      app.result.assertions.push(
        'Genuine v3 continuable and non-continuable histories and receipts migrate without creating Projects or contacting the provider'
      )
    },
    (app) => seed(app, false)
  )
  await scenario(
    'PJMigration-rollback',
    async (app) => {
      await app.browser.$('[data-slot="storage-error"]').waitForDisplayed()
      assert.deepEqual(await readFile(dbPath(app)), app.beforeBytes)
      assert.deepEqual(await app.records(), [])
      app.result.assertions.push(
        'Conflicting projects table causes migration failure with the original database bytes intact'
      )
    },
    (app) => seed(app, true)
  )
  await scenario('PJFork', async (app) => {
    const source = await create(app, 'first anchor')
    await follow(app, 'later in source', 2)
    const original = sessions(app).find((row) => row.id === source)
    const action = 'button[aria-label="Fork from this response"]'
    const first = app.browser.$(action)
    await first.waitForExist()
    await first.execute((button) => button.focus())
    const focus = await app.browser.execute((selector) => {
      const button = document.querySelector(selector)
      return {
        active: document.hasFocus(),
        focused: button === document.activeElement,
        within: button.closest('[data-slot="assistant-message"]').matches(':focus-within')
      }
    }, action)
    app.result.replyFocus = focus
    assert.equal(focus.focused, true)
    if (focus.active || focus.within) {
      await until(
        () => first.execute((button) => getComputedStyle(button).opacity === '1'),
        'focus reveals Fork from this response'
      )
    } else {
      app.result.focusLimit = 'Inactive WebKit window did not expose CSS focus-within'
    }
    await app.appearance('reply-action')
    await first.click()
    const marker = '[data-slot="fork-marker"][data-direction="from"]'
    await app.browser.$(marker).waitForDisplayed()
    await until(async () => (await app.browser.$$('[data-turn-status]')).length === 1, 'only inherited first reply')
    assert.equal(await app.browser.$(action).isExisting(), false)
    assert.equal(await app.browser.$('button[aria-label="Fork session"]').isExisting(), false)
    const fork = sessions(app).find((row) => row.fork?.sourceId === source)
    assert.equal(fork.fork.turnId, original.turns[0].id)
    assert.equal(fork.turns.length, 0)
    assert.equal(fork.providerConversationReference, null)
    assert.equal(
      (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'thread/fork').length,
      0
    )
    await app.appearance('inherited')
    await follow(app, 'independent follow-up', 2)
    const bound = sessions(app).find((row) => row.id === fork.id)
    assert.ok(bound.providerConversationReference)
    assert.notEqual(bound.providerConversationReference, original.providerConversationReference)
    assert.equal(bound.turns.length, 1)
    assert.deepEqual(sessions(app).find((row) => row.id === source).turns, original.turns)
    const forks = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'thread/fork')
    assert.equal(forks.length, 1)
    assert.equal(forks[0].message.params.threadId, original.providerConversationReference)
    assert.ok(forks[0].message.params.lastTurnId && forks[0].message.params.lastTurnId === fork.fork.boundary)
    await app.appearance('bound')
    await app.browser.$(marker + ' button').click()
    await app.browser.$('[data-slot="fork-marker"][data-direction="to"]').waitForDisplayed()
    await app.appearance('source')
    await app.browser.$('button[aria-label="Fork session"]').click()
    await app.browser.$(marker).waitForDisplayed()
    const latest = sessions(app).find((row) => row.fork?.turnId === original.turns[1].id)
    assert.ok(latest)
    await app.gate('start-failure')
    const input = app.browser.$('textarea[aria-label="Message"]')
    const retry = 'Keep this message'
    await input.setValue(retry)
    await browserFiles(app, 'paste', [
      { name: 'note.txt', type: 'text/plain', base64: Buffer.from('a saved note').toString('base64') }
    ])
    const chip = app.browser.$('ul[aria-label="Attachments"] button[aria-label="Inspect note.txt"]')
    await chip.waitForDisplayed()
    const send = app.browser.$('button[aria-label="Send"]')
    await send.waitForEnabled()
    await send.click()
    await app.browser.$('[data-turn-status="failed"]').waitForDisplayed()
    await send.waitForEnabled()
    assert.equal(await input.getValue(), retry)
    assert.equal(await chip.isDisplayed(), true)
    assert.equal(sessions(app).find((row) => row.id === latest.id).providerConversationReference, null)
    await rm(join(app.control, 'start-failure'))
    await send.click()
    await until(
      async () => (await app.browser.$$('[data-turn-status="completed"]')).length === 3,
      'retry completed with inherited Turns'
    )
    await until(async () => (await input.getValue()) === '' && !(await chip.isExisting()), 'draft clears after retry')
    assert.equal(
      (await app.browser.$$('[data-slot="saved-attachments"] button[aria-label="Inspect note.txt"]')).length,
      2
    )
    app.result.assertions.push(
      'Window bar forks at latest. A refused fork keeps text and attachment for an explicit retry.',
      'Fork from first reply excludes later work, opens lazily and sends once to a distinct thread'
    )
  })
  await scenario('PJ1', async (app) => {
    await passiveStartup(app, [])
    const a = await add(app, await folder())
    const b = await add(app, await folder())
    assert.equal((await add(app, a.root)).id, a.id)
    assert.equal(projects(app).length, 2)
    await until(async () => (await app.browser.$$('[data-project-id]')).length === 2, 'both Project groups visible')
    await projectAction(app, a, 'Rename')
    await rename(app, 'input[aria-label="Project title"]', 'Renamed project')
    a.name = 'Renamed project'
    await until(() => projects(app).find((p) => p.id === a.id)?.name === a.name, 'renamed Project stored')
    await until(
      async () => (await app.browser.$(`[data-project-id="${a.id}"]`).getAttribute('aria-label')) === a.name,
      'renamed Project visible'
    )
    assert.equal(await app.browser.$(`[data-project-id="${a.id}"] > div:first-child span.text-row`).getText(), a.name)
    await projectAction(app, b, 'Move up')
    await until(() => projects(app)[0]?.id === b.id, 'manual Project order changed')
    await projectAction(app, b, 'Pin')
    await until(() => projects(app).find((p) => p.id === b.id)?.pinned, 'Project pinned')
    const before = await saved(app, 'before-relaunch')
    const visible = await app.browser.$$('[data-project-id]').map((e) => e.getAttribute('data-project-id'))
    assert.deepEqual(visible, [b.id, a.id])
    await app.close()
    assert.deepEqual(await app.records(), before.traffic, 'Project organization stays passive through Quit')
    await app.open()
    const checked = await passiveStartup(app, before.traffic)
    assert.deepEqual(await app.browser.$$('[data-project-id]').map((e) => e.getAttribute('data-project-id')), visible)
    assert.deepEqual(projects(app), before.projects)
    assert.equal(projects(app).find((p) => p.id === a.id)?.name, a.name)
    assert.equal(await app.browser.$(`[data-project-id="${a.id}"]`).getAttribute('aria-label'), a.name)
    assert.equal(await app.browser.$(`[data-project-id="${a.id}"] > div:first-child span.text-row`).getText(), a.name)
    assert.deepEqual(await app.records(), checked)
    app.result.assertions.push('Rename, pin, move, duplicate root and Project order survive relaunch')
    if (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1')
      app.result.inputLimit = 'Native folder chooser was not exercised'
  })
  await scenario('PJ2', async (app) => {
    const third = await create(app, 'Folder Session')
    const a = await add(app, await folder())
    const b = await add(app, await folder())
    await draftProject(app, a)
    const first = await create(app, 'First Project Session')
    await draftProject(app, b)
    const second = await create(app, 'Second Project Session')
    const before = await saved(app, 'before-relaunch')
    assert.equal(before.history.sessions.find((s) => s.id === first).projectId, a.id)
    assert.equal(before.history.sessions.find((s) => s.id === second).projectId, b.id)
    assert.equal(before.history.sessions.find((s) => s.id === third).projectId, null)
    assert.equal((await app.browser.$$(`[data-project-id="${a.id}"] [data-session-row-id]`)).length, 1)
    assert.equal((await app.browser.$$(`[data-project-id="${b.id}"] [data-session-row-id]`)).length, 1)
    // The folder Session is listed under Recents, after every Project group.
    const placement = await app.browser.execute((id) => {
      const groups = [...document.querySelectorAll('[data-project-id]')]
      const row = document.querySelector(`[data-session-row-id="${id}"]`)
      return (
        Boolean(row?.closest('section[aria-label="Recents"]')) &&
        groups.every((group) => Boolean(group.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING))
      )
    }, third)
    assert.equal(placement, true)
    await app.close()
    await app.open()
    const checked = await passiveStartup(
      app,
      before.traffic,
      before.history.sessions.map((session) => session.providerConversationReference)
    )
    for (const session of before.history.sessions) await detail(app, session.id, session)
    assert.deepEqual(await app.records(), checked)
    app.result.assertions.push('Three target histories restore under their Projects or plain folder')
    if (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1')
      app.result.inputLimit = 'Native folder chooser was not exercised'
  })
  await scenario('PJManaged', managedLaunch, async (app) => {
    app.managedWorkspace = true
    app.dataDir = await realpath(await mkdtemp(join(tmpdir(), 'bytebite-code-managed-data-')))
  })
  await scenario('PJ3', async (app) => {
    await app.setup()
    await app.send('First Session')
    const first = (await app.identity()).session
    await app.gate('continue')
    await app.terminal('completed')
    await app.browser.$('button[aria-label="New session tab"]').click()
    await app.browser.$('[data-tab-id="#new-session"][data-current="true"]').waitForExist()
    await app.browser.$(`[data-tab-id="${first}"]`).waitForExist()
    const otherWorkspace = await folder()
    await app.seedProject(otherWorkspace)
    await app.chooseProject(basename(otherWorkspace))
    await app.setup()
    // Gate settlement while another Session is selected.
    await rm(join(app.control, 'continue'))
    await app.send('Second Session')
    const second = (await app.identity()).session
    await app.partial()
    await app.selectSession(first)
    await app.gate('continue')
    await until(() => sessions(app).find((s) => s.id === second)?.unread, 'unselected settlement marks unread')
    await app.selectSession(second)
    await until(() => !sessions(app).find((s) => s.id === second)?.unread, 'selection clears unread')
    await app.selectSession(first)
    const composer = app.browser.$('textarea[aria-label="Message"]')
    await composer.setValue('Must not send during selection')
    const beforeSelection = sessions(app).map((session) => [session.id, session.turns.map((turn) => turn.id)])
    const beforeTraffic = await app.records()
    // Tauri defines invoke as non-writable. Delay only the actual custom-protocol
    // fetch for this selection, forwarding its unmodified request and response.
    const installed = await app.browser.execute(() => {
      const original = window.fetch
      const target = window.__TAURI_INTERNALS__.convertFileSrc('dispatch', 'ipc')
      let release
      const gate = new Promise((resolve) => {
        release = resolve
      })
      const state = { held: false, release, original }
      window.__selectionAcceptance = state
      const wrapper = async function (...args) {
        let command
        try {
          command = JSON.parse(args[1]?.body ?? '{}').command
        } catch {
          /* not JSON IPC */
        }
        if (String(args[0]) === target && command?.kind === 'selectSession') {
          state.held = true
          await gate
        }
        return original.apply(this, args)
      }
      window.fetch = wrapper
      return window.fetch === wrapper
    })
    assert.equal(installed, true, 'Selection transport gate installed')
    try {
      await app.browser.$(`[data-session-row-id="${second}"] [role="button"]`).click()
      await until(() => app.browser.execute(() => window.__selectionAcceptance.held), 'selection dispatch held')
      assert.equal((await app.identity()).session, first, 'old Session remains rendered while selection is pending')
      assert.equal(
        await app.browser.$('button[aria-label="Send"]').isEnabled(),
        false,
        'Send is disabled during pending selection'
      )
      assert.deepEqual(
        sessions(app).map((session) => [session.id, session.turns.map((turn) => turn.id)]),
        beforeSelection
      )
      assert.deepEqual(await app.records(), beforeTraffic)
      await app.capture('selection-pending')
    } finally {
      await app.browser.execute(() => {
        const state = window.__selectionAcceptance
        if (state) {
          window.fetch = state.original
          state.release()
          delete window.__selectionAcceptance
        }
      })
    }
    await until(async () => (await app.identity()).session === second, 'new Session selected after release')
    assert.deepEqual(
      sessions(app).map((session) => [session.id, session.turns.map((turn) => turn.id)]),
      beforeSelection
    )
    assert.deepEqual(await app.records(), beforeTraffic)
    const traffic = await app.records()
    await app.browser.$('button[aria-label="Hide sidebar"]').click()
    const tabAction = async (id, label) => {
      await app.browser.$(`[data-tab-id="${id}"] button[aria-label^="Session actions: "]`).click()
      await app.browser.keys('ArrowDown')
      if (label === 'Pin') {
        await app.browser.$('[role="menu"][data-state="open"]').waitForDisplayed()
        await app.appearance('session-tab-actions')
      }
      await chooseMenu(app, label)
    }
    await tabAction(first, 'Pin')
    await until(() => sessions(app).find((session) => session.id === first)?.pinned, 'inactive tab Session pinned')
    assert.equal(sessions(app).find((session) => session.id === second)?.pinned, false)
    assert.equal((await app.identity()).session, second)
    await tabAction(first, 'Unpin')
    await until(() => !sessions(app).find((session) => session.id === first)?.pinned, 'inactive tab Session unpinned')
    await tabAction(second, 'Rename')
    const editor = app.browser.$('input[aria-label="Session title"]')
    await editor.waitForDisplayed()
    assert.equal(
      await app.browser.execute(() => document.activeElement?.getAttribute('aria-label') === 'Session title'),
      true
    )
    await rename(app, 'input[aria-label="Session title"]', 'Renamed Session')
    await sessionAction(app, second, 'Renamed Session', 'Pin')
    await until(() => sessions(app).find((s) => s.id === second)?.pinned, 'Session pinned')
    await sessionAction(app, second, 'Renamed Session', 'Unpin')
    await sessionAction(app, second, 'Renamed Session', 'Mark as unread')
    await until(() => sessions(app).find((s) => s.id === second)?.unread, 'manual unread')
    await sessionAction(app, second, 'Renamed Session', 'Mark as read')
    await until(() => !sessions(app).find((s) => s.id === second)?.unread, 'manual read')
    assert.deepEqual(await app.records(), traffic)
    await saved(app, 'organized')
    app.result.assertions.push(
      'The inactive tab pins its own Session without selecting it; the current tab can rename through the same menu as the sidebar.'
    )
    app.result.assertions.push(
      'Pending selection disables Send without a new Turn or provider traffic; titlebar rename reveals and focuses its editor; unread and pin controls work'
    )
  })
  await scenario('PJ4', async (app) => {
    await app.setup()
    await app.send('Promote first')
    const first = (await app.identity()).session
    await app.gate('continue')
    await app.terminal('completed')
    await app.newSession()
    await app.setup()
    await app.send('Promote second')
    const second = (await app.identity()).session
    await app.terminal('completed')
    const before = await saved(app, 'before-promotion')
    await sessionAction(app, second, 'Promote second', 'Make this folder a project')
    const root = await realpath(app.workspace)
    const project = await until(() => projects(app).find((p) => p.root === root), 'folder promoted')
    const after = await saved(app, 'after-promotion')
    for (const id of [first, second]) {
      const old = before.history.sessions.find((s) => s.id === id)
      const next = after.history.sessions.find((s) => s.id === id)
      assert.deepEqual({ ...next, projectId: null }, old)
      assert.equal(next.projectId, project.id)
    }
    assert.deepEqual(after.traffic, before.traffic)
    await app.selectSession(first)
    await follow(app, 'Continue after promotion', 2)
    assert.equal(
      sessions(app).find((s) => s.id === first).providerConversationReference,
      before.history.sessions.find((s) => s.id === first).providerConversationReference
    )
    app.result.assertions.push(
      'Promotion attaches both folder Sessions without changing histories or provider traffic; a subsequent Turn continues the original conversation'
    )
  })
  await scenario('PJ5', async (app) => {
    const path = await folder()
    const project = await add(app, path)
    await draftProject(app, project)
    await setupTarget(app)
    await rm(join(app.control, 'continue'), { force: true })
    await app.send('Active Session')
    const active = (await app.identity()).session
    await app.partial()
    // The visible path: Delete… and its confirmation stay offered, and the engine's refusal is shown.
    await sessionAction(app, active, 'Active Session', 'Delete…')
    await app.browser.$('[role="dialog"]').$('button=Delete').click()
    const refusal = 'Stop the active turn and wait for cleanup before deleting this session'
    await until(
      async () =>
        (await app.browser.$$('[data-slot="toned-notice"]').map((notice) => notice.getText())).some(
          (text) => text.includes('Could not complete the action') && text.includes(refusal)
        ),
      'active deletion refusal shown'
    )
    assert.ok(
      sessions(app).some((s) => s.id === active),
      'refused Session kept'
    )
    assert.equal(await app.state(), 'working')
    await app.capture('active-deletion-refused')
    const rejected = await dispatch(app, { kind: 'deleteSession', commandId: randomUUID(), sessionId: active })
    assert.equal(rejected.accepted, false)
    await app.gate('continue')
    await app.terminal('completed')
    await draftProject(app, project)
    const survivor = await create(app, 'Surviving Session')
    const before = await saved(app, 'before-deletion')
    const deletedThread = before.history.sessions.find((s) => s.id === active).providerConversationReference
    const workspaceFiles = await files(path)
    await sessionAction(app, active, 'Active Session', 'Delete…')
    await app.browser.$('[role="dialog"]').$('button=Delete').click()
    await until(() => !sessions(app).some((s) => s.id === active), 'Session removed')
    await until(
      async () =>
        (await app.records())
          .slice(before.traffic.length)
          .some(
            (record) =>
              record.direction === 'in' &&
              record.message.method === 'thread/closed' &&
              record.message.params.threadId === deletedThread
          ),
      'deleted Session thread closed'
    )
    await projectAction(app, project, 'Remove…')
    await app.browser.$('[role="dialog"]').$('button=Remove').click()
    await until(() => !projects(app).some((p) => p.id === project.id), 'Project removed')
    const after = await saved(app, 'after-deletion')
    const old = before.history.sessions.find((s) => s.id === survivor)
    assert.deepEqual(
      after.history.sessions.find((s) => s.id === survivor),
      { ...old, projectId: null }
    )
    assert.deepEqual(await files(path), workspaceFiles)
    assertCodexTeardown(after.traffic, before.traffic, [deletedThread], { reaped: false, confirmed: true })
    await app.close()
    await app.open()
    const checked = await passiveStartup(app, after.traffic, [old.providerConversationReference])
    assert.ok(!sessions(app).some((s) => s.id === active))
    await detail(app, survivor, old)
    assert.deepEqual(await app.records(), checked)
    app.result.assertions.push(
      'Delete… on an active Session shows the refusal and keeps it, and the direct command is refused; confirmed deletion releases only its thread, preserving the workspace and surviving history without starting new provider work'
    )
    if (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1')
      app.result.inputLimit = 'Native folder chooser was not exercised'
  })
  await scenario('PJ6', async (app) => {
    const missingPath = await folder()
    const missing = await add(app, missingPath)
    const other = await add(app, await folder())
    await draftProject(app, missing)
    const id = await create(app, 'History in missing folder')
    const original = sessions(app).find((s) => s.id === id)
    if (process.platform === 'win32') {
      // On Windows a running process holds its working folder, and the Session's provider
      // stays running in this one after its Turn, so the folder cannot be removed under it.
      // Quit ends the provider; the relaunched app then meets the missing folder.
      const before = await app.records()
      await app.close()
      await rm(missingPath, { recursive: true })
      await app.open()
      await passiveStartup(app, before, [original.providerConversationReference])
      app.result.folderRemoved = 'after Quit: Windows keeps a folder a provider works in from being removed'
    } else await rm(missingPath, { recursive: true })
    await app.selectSession(id)
    assert.ok((await app.text()).includes('Codex peer finished.'))
    const traffic = await app.records()
    await app.browser.$('textarea[aria-label="Message"]').setValue('Refuse missing folder follow-up')
    await app.browser.$('button[aria-label="Send"]').click()
    await until(
      async () =>
        (await app.browser.$$('[role="alert"]').map((e) => e.getText())).some((text) => text.includes(missingPath)),
      'missing folder follow-up error'
    )
    assert.equal(sessions(app).find((s) => s.id === id).turns.length, original.turns.length)
    await draftProject(app, missing)
    assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
    assert.equal(await app.browser.$('button[aria-label="Send"]').isEnabled(), false)
    assert.equal(
      (await dispatch(app, { kind: 'startSession', commandId: randomUUID(), text: 'Refuse new Session' })).accepted,
      false
    )
    await until(
      async () =>
        (await app.browser.$$('[role="alert"]').map((e) => e.getText())).some((text) => text.includes(missingPath)),
      'missing folder new Session error'
    )
    assert.deepEqual(await app.records(), traffic)
    await draftProject(app, other)
    await create(app, 'Other Project works')
    await saved(app, 'other-project-completed')
    app.result.assertions.push(
      'Missing Project history remains readable; new and continued work are refused with the folder named while another Project works'
    )
    if (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1')
      app.result.inputLimit = 'Native folder chooser was not exercised'
  })
  await scenario('PJ7', sessionWorktrees, async (app) => {
    app.workspace = await gitRepository()
  })
  // Live worktree Turns run only when named; never in the default run.
  for (const [id, App] of [
    ['PJL7-codex', CodexApp],
    ['PJL7-claude', ClaudeApp]
  ]) {
    if (only !== id) continue
    const app = new App(service, binary, run, id, 'ordinary', true)
    app.workspace = await gitRepository()
    try {
      await app.run(liveWorktreeTurn)
    } catch (error) {
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  assert.ok(results.length, `No Projects case selected: ${only}`)
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
  const limited = results.filter((r) => r.inputLimit)
  if (limited.length) {
    for (const result of limited) result.status = 'unverified'
    await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    const error = new Error(`Native folder chooser was not exercised in ${limited.map((r) => r.id).join(', ')}`)
    error.code = 'NATIVE_INPUT_UNVERIFIED'
    throw error
  }
  throwIfUnverified(results)
}
