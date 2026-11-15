import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { chmod, lstat, mkdir, mkdtemp, readFile, readlink, rename, rm, symlink, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { until } from './codex-app.mjs'

// Git mutations below only prepare this scenario's disposable external workspace.
function git(app, ...args) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_')))
  return execFileSync('git', ['-C', app.workspace, '-c', 'core.hooksPath=/dev/null', ...args], {
    env: { ...env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0' },
    encoding: 'utf8'
  })
}
async function identity(app) {
  return {
    index: (await readFile(join(app.workspace, '.git/index'))).toString('base64'),
    head: git(app, 'rev-parse', 'HEAD'),
    refs: git(app, 'for-each-ref')
  }
}
const panel = (app) => app.browser.$('[data-slot="changes-panel"]')
const section = (app, path, layer) =>
  panel(app).$(`[data-change-path=${JSON.stringify(path)}][data-change-layer="${layer}"]`)

async function loaded(app, count) {
  await until(
    async () =>
      (await panel(app).$$('[data-change-path]')).length === count &&
      (await panel(app).$('button[aria-label="Refresh changes"]').isEnabled()),
    `${count} current workspace entries`
  )
}
async function refresh(app, count) {
  await panel(app).$('button[aria-label="Refresh changes"]').click()
  if (count !== undefined) await loaded(app, count)
}
async function rows(app, path, layer) {
  return app.browser.execute(
    (path, layer) => {
      const file = [...document.querySelectorAll('[data-change-path]')].find(
        (node) => node.dataset.changePath === path && node.dataset.changeLayer === layer
      )
      return [...(file?.querySelector('diffs-container')?.shadowRoot?.querySelectorAll('[data-line]') ?? [])].map(
        (node) => node.textContent.replace(/\n$/, '')
      )
    },
    path,
    layer
  )
}
async function expand(app, path, layer) {
  const file = section(app, path, layer)
  const disclosure = file.$('button[aria-expanded]')
  if ((await disclosure.getAttribute('aria-expanded')) !== 'true') await disclosure.click()
  return file
}
async function copy(app, path, layer, expected) {
  const previous = execFileSync('/usr/bin/pbpaste')
  try {
    const button = section(app, path, layer).$('button[aria-label="Copy diff"]')
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', 'workspace diff copied')
    assert.equal(execFileSync('/usr/bin/pbpaste', { encoding: 'utf8' }), expected)
    app.result.assertions.push(`Exact OS clipboard for ${layer} ${path}`)
  } finally {
    execFileSync('/usr/bin/pbcopy', { input: previous })
  }
}
async function quiet(app) {
  const text = await panel(app).getText()
  assert.match(text, /Uncommitted/)
  assert.doesNotMatch(text, /All changes|Turn \d|Revert|Initialize Git|checkpoint/i)
  assert.equal(await panel(app).$('button[aria-haspopup="menu"]').isExisting(), false)
}

export async function workspaceChanges(app) {
  await app.setup()
  await app.browser.$('button=Connection details').click()
  git(app, 'init', '-q')
  git(app, 'config', 'user.name', 'Sphyrna native fixture')
  git(app, 'config', 'user.email', 'test@example.invalid')
  await writeFile(join(app.workspace, '.gitignore'), '.codex/\nignored.txt\n')
  await writeFile(join(app.workspace, 'same.txt'), 'original\n')
  await writeFile(join(app.workspace, 'deleted.txt'), 'deleted original\n')
  git(app, 'add', '.')
  git(app, 'commit', '-qm', 'Native disposable baseline')
  await writeFile(join(app.workspace, 'same.txt'), 'staged\n')
  git(app, 'add', 'same.txt')
  await writeFile(join(app.workspace, 'same.txt'), 'original\n')
  await rm(join(app.workspace, 'deleted.txt'))
  await writeFile(join(app.workspace, 'new.txt'), 'A new workspace file.\n')
  await writeFile(join(app.workspace, 'ignored.txt'), 'ignored\n')
  await writeFile(join(app.workspace, 'binary.bin'), Buffer.from([0, 1, 2]))
  await writeFile(join(app.workspace, 'large.txt'), 'x'.repeat(1024 * 1024 + 1))
  await app.send('Show actual current workspace changes')
  await app.partial()
  const session = (await app.identity()).session
  const before = await identity(app)
  await app.browser.$('button[aria-label="Show changes"]').click()
  await loaded(app, 6)
  await quiet(app)
  assert.match(await panel(app).getText(), /5 files/)
  assert.equal(await section(app, 'ignored.txt', 'untracked').isExisting(), false)
  assert.equal(await section(app, 'same.txt', 'staged').isExisting(), true)
  assert.equal(await section(app, 'same.txt', 'unstaged').isExisting(), true)
  await app.appearance('workspace-current-folded')
  await expand(app, 'same.txt', 'staged')
  await until(async () => (await rows(app, 'same.txt', 'staged')).includes('staged'), 'staged Pierre patch')
  assert.deepEqual(await rows(app, 'same.txt', 'staged'), ['original', 'staged'])
  await copy(
    app,
    'same.txt',
    'staged',
    git(app, 'diff', '--cached', '--no-color', '--no-ext-diff', '--no-textconv', '--no-renames', '--', 'same.txt')
  )
  await app.appearance('workspace-current-staged')
  await expand(app, 'same.txt', 'unstaged')
  await until(async () => (await rows(app, 'same.txt', 'unstaged')).includes('original'), 'unstaged Pierre patch')
  assert.deepEqual(await rows(app, 'same.txt', 'unstaged'), ['staged', 'original'])
  await expand(app, 'new.txt', 'untracked')
  await until(
    async () => (await rows(app, 'new.txt', 'untracked')).includes('A new workspace file.'),
    'new file Pierre patch'
  )
  await copy(
    app,
    'new.txt',
    'untracked',
    'diff --git "a/new.txt" "b/new.txt"\nnew file mode 100644\n--- /dev/null\n+++ "b/new.txt"\n@@ -0,0 +1,1 @@\n+A new workspace file.\n'
  )
  const binary = await expand(app, 'binary.bin', 'untracked')
  assert.match(await binary.getText(), /Binary file changed/)
  assert.equal(await binary.$('button[aria-label="Copy diff"]').isExisting(), false)
  const large = await expand(app, 'large.txt', 'untracked')
  assert.match(await large.getText(), /exceeds the preview limit/)
  assert.equal(await large.$('button[aria-label="Copy diff"]').isExisting(), false)
  for (const path of ['binary.bin', 'large.txt']) {
    const accessibleText = await section(app, path, 'untracked').$('button[aria-expanded]').getProperty('textContent')
    assert.doesNotMatch(
      accessibleText,
      /0 added, 0 removed/,
      'unknown counts are absent from accessible disclosure text'
    )
  }
  await app.appearance('workspace-current-limits')
  assert.deepEqual(await identity(app), before, 'preview preserved index, HEAD and refs')
  assert.equal(await readFile(join(app.workspace, 'same.txt'), 'utf8'), 'original\n')
  app.result.assertions.push(
    'Real Git staged/unstaged cancellation, deletion, untracked, ignored, binary and large; no Git metadata mutation'
  )

  // External edits are re-read by visible Refresh and by reopening the panel.
  const long = '🙂Türkçe_日本語'.repeat(50)
  await writeFile(join(app.workspace, 'new.txt'), `External ${long}\n`)
  await refresh(app, 6)
  await expand(app, 'new.txt', 'untracked')
  await until(
    async () => (await rows(app, 'new.txt', 'untracked')).includes(`External ${long}`),
    'external edit refreshed'
  )
  await panel(app).$('button[aria-label="Do not wrap lines"]').click()
  await until(
    () =>
      app.browser.execute(() => {
        const file = document.querySelector('[data-change-path="new.txt"] diffs-container')?.shadowRoot
        return !!file?.querySelector('[data-overflow="scroll"]')
      }),
    'wrap disabled'
  )
  await panel(app).$('button[aria-label="Wrap lines"]').click()
  await app.browser.$('button[aria-label="Hide sidebar"]').click()
  await app.browser.setWindowSize(850, 740)
  await app.appearance('workspace-current-narrow')
  assert.ok(
    await app.browser.execute(() => {
      const panel = document.querySelector('[data-slot="changes-panel"]')
      return panel.scrollWidth <= panel.clientWidth + 1
    }),
    'narrow Changes panel does not overflow'
  )
  await app.browser.setWindowSize(1280, 850)
  await app.browser.$('button[aria-label="Show sidebar"]').click()
  await panel(app).$('button[aria-label="Close changes"]').click()
  await writeFile(join(app.workspace, 'reopened.txt'), 'Read on reopen\n')
  await app.browser.$('button[aria-label="Show changes"]').click()
  await loaded(app, 7)

  // The terminal event refreshes the already-open panel after actual provider file work.
  await app.gate('continue')
  await app.terminal('completed')
  await loaded(app, 8)
  assert.equal(await section(app, 'ordinary.txt', 'untracked').isExisting(), true)
  await app.appearance('workspace-provider-settled')
  app.result.assertions.push(
    'Manual external refresh, reopen refresh, wrap toggle, narrow layout and automatic settled-Turn refresh'
  )

  await app.close()
  await app.open()
  await app.selectSession(session)
  await app.browser.$('button[aria-label="Show changes"]').click()
  await loaded(app, 8)
  await quiet(app)
  app.result.assertions.push('Restart reloads current Git state for the persisted Session')

  const originalWorkspace = app.workspace
  const otherWorkspace = originalWorkspace + '-other'
  await mkdir(otherWorkspace)
  await writeFile(join(otherWorkspace, 'fixture.txt'), 'SPHYRNA fixture 42\n')
  await panel(app).$('button[aria-label="Close changes"]').click()
  await app.newSession()
  app.workspace = otherWorkspace
  await app.setup()
  await app.send('Open a different non-Git workspace')
  await app.terminal('completed')
  await app.browser.$('button[aria-label="Show changes"]').click()
  await until(
    async () => (await panel(app).getText()).includes('This folder is not a Git repository.'),
    'other Session workspace'
  )
  assert.equal(await section(app, 'same.txt', 'staged').isExisting(), false)
  await app.selectSession(session)
  if (!(await panel(app).isExisting())) await app.browser.$('button[aria-label="Show changes"]').click()
  await loaded(app, 8)
  app.workspace = originalWorkspace
  app.result.assertions.push('Switching actual Sessions shows the selected workspace and clears previous files')

  // Honest no-repo / unavailable / error / retry states, exercised through visible controls.
  await rename(join(app.workspace, '.git'), join(app.workspace, '.git-hidden'))
  await refresh(app)
  await until(async () => (await panel(app).getText()).includes('This folder is not a Git repository.'), 'no Git state')
  await quiet(app)
  await app.appearance('workspace-no-git')
  await rename(join(app.workspace, '.git-hidden'), join(app.workspace, '.git'))
  await refresh(app, 8)
  git(app, 'config', 'filter.blocked.clean', 'cat')
  await refresh(app)
  await until(
    async () => (await panel(app).getText()).includes('Git clean/process filters are not supported'),
    'unsupported filter state'
  )
  await app.appearance('workspace-filter-unavailable')
  git(app, 'config', '--unset', 'filter.blocked.clean')
  await panel(app).$('button=Retry').click()
  await loaded(app, 8)
  const realIndex = join(app.workspace, '.git/index')
  await rename(realIndex, realIndex + '.hidden')
  await writeFile(realIndex, 'corrupt disposable index')
  await refresh(app)
  await until(async () => (await panel(app).getText()).includes('Git preview failed:'), 'Git query error state')
  assert.doesNotMatch(await panel(app).getText(), /No changes to display/)
  await app.appearance('workspace-query-error')
  await rm(realIndex)
  await rename(realIndex + '.hidden', realIndex)
  await panel(app).$('button=Retry').click()
  await loaded(app, 8)

  // Only the fixture prepares a clean state; the product never stages or commits.
  git(app, 'add', '.')
  git(app, 'commit', '-qm', 'Native disposable clean state')
  await refresh(app, 0)
  await until(async () => (await panel(app).getText()).includes('No changes to display'), 'clean workspace')
  await app.appearance('workspace-clean')
  const hiddenWorkspace = app.workspace + '-hidden'
  await rename(app.workspace, hiddenWorkspace)
  try {
    await refresh(app)
    await until(
      async () => (await panel(app).getText()).includes('Workspace folder is unavailable.'),
      'missing folder state'
    )
    await app.appearance('workspace-folder-unavailable')
  } finally {
    await rename(hiddenWorkspace, app.workspace)
  }
  await panel(app).$('button=Retry').click()
  await loaded(app, 0)
  await writeFile(join(app.workspace, 'run.sh'), '#!/bin/sh\necho exact\n')
  await chmod(join(app.workspace, 'run.sh'), 0o755)
  await symlink('run.sh', join(app.workspace, 'shortcut'))
  await refresh(app, 2)
  const applied = await mkdtemp(join(tmpdir(), 'sphyrna-patch-copy-'))
  const previousClipboard = execFileSync('/usr/bin/pbpaste')
  try {
    execFileSync('git', ['-C', applied, 'init', '-q'])
    for (const path of ['run.sh', 'shortcut']) {
      await expand(app, path, 'untracked')
      const button = section(app, path, 'untracked').$('button[aria-label="Copy diff"]')
      await button.click()
      await until(async () => (await button.getAttribute('aria-label')) === 'Copied', 'mode-preserving patch copied')
      const patch = execFileSync('/usr/bin/pbpaste')
      execFileSync('git', ['-C', applied, 'apply', '-'], { input: patch })
    }
    assert.notEqual((await lstat(join(applied, 'run.sh'))).mode & 0o111, 0)
    assert.equal(await readFile(join(applied, 'run.sh'), 'utf8'), '#!/bin/sh\necho exact\n')
    assert.ok((await lstat(join(applied, 'shortcut'))).isSymbolicLink())
    assert.equal(await readlink(join(applied, 'shortcut')), 'run.sh')
    await app.appearance('workspace-mode-preserving-copy')
    app.result.assertions.push(
      'Actual OS clipboard patches preserve executable permission and symlink type when applied in a disposable repository; unavailable counts are not announced as zero'
    )
  } finally {
    execFileSync('/usr/bin/pbcopy', { input: previousClipboard })
    await rm(applied, { recursive: true, force: true })
  }
  app.result.assertions.push(
    'No Git, configured filter, actual Git failure, missing folder, Retry and clean are distinct visible states'
  )
}
