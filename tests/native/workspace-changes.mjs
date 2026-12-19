import assert from 'node:assert/strict'
import { readClipboard, readClipboardText, writeClipboard } from './os-clipboard.mjs'
import { execFileSync } from 'node:child_process'
import { chmod, lstat, mkdir, mkdtemp, readFile, readlink, rename, rm, symlink, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { tmpdir } from 'node:os'
import { showChanges, until } from './codex-app.mjs'

// Git mutations below only prepare this scenario's disposable external workspace.
function runGit(workspace, args, input) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_')))
  return execFileSync('git', ['-C', workspace, '-c', 'core.hooksPath=/dev/null', ...args], {
    env: { ...env, GIT_OPTIONAL_LOCKS: '0', GIT_TERMINAL_PROMPT: '0' },
    encoding: 'utf8',
    input
  })
}
export function commitWorkspaceBaseline(workspace) {
  runGit(workspace, ['init', '-q', '-b', 'native-workspace'])
  runGit(workspace, ['add', '.'])
  runGit(workspace, [
    '-c',
    'user.name=ByteBite Code native fixture',
    '-c',
    'user.email=test@example.invalid',
    '-c',
    'commit.gpgSign=false',
    'commit',
    '-qm',
    'Native disposable baseline'
  ])
}

function git(app, ...args) {
  return runGit(app.workspace, args)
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
      (await app.browser.$('button[aria-label="Refresh changes"]').getAttribute('aria-busy')) !== 'true',
    `${count} current workspace entries`
  )
}
async function refresh(app, count) {
  await app.browser.$('button[aria-label="Refresh changes"]').click()
  if (count !== undefined) await loaded(app, count)
}
async function signedRows(app, path, layer) {
  return app.browser.execute(
    (path, layer) => {
      const file = [...document.querySelectorAll('[data-change-path]')].find(
        (node) => node.dataset.changePath === path && node.dataset.changeLayer === layer
      )
      return [...(file?.querySelectorAll('diffs-container') ?? [])].flatMap((container) =>
        [...(container.shadowRoot?.querySelectorAll('[data-line]') ?? [])].map((line) => {
          const indicator = getComputedStyle(line, '::before').content
          return [indicator === '"+"' ? '+' : indicator === '"-"' ? '-' : ' ', line.textContent.replace(/\n$/, '')]
        })
      )
    },
    path,
    layer
  )
}
async function rows(app, path, layer) {
  return (await signedRows(app, path, layer)).map(([, line]) => line)
}
async function expand(app, path, layer) {
  const file = section(app, path, layer)
  const disclosure = file.$('button[aria-expanded]')
  if ((await disclosure.getAttribute('aria-expanded')) !== 'true') await disclosure.click()
  return file
}
async function copiedDiff(app, path, layer) {
  const previous = readClipboard()
  try {
    const button = section(app, path, layer).$('button[aria-label="Copy diff"]')
    await button.click()
    await until(async () => (await button.getAttribute('aria-label')) === 'Copied', 'workspace diff copied')
    return readClipboardText()
  } finally {
    writeClipboard(previous)
  }
}
async function copy(app, path, layer, expected) {
  assert.equal(await copiedDiff(app, path, layer), expected)
  app.result.assertions.push(`Exact OS clipboard for ${layer} ${path}`)
}
async function quiet(app) {
  const tab = await app.browser.$('[data-slot="panel-tab"][data-current="true"]').getText()
  assert.match(tab, /^Changes/)
  const text = await panel(app).getText()
  assert.doesNotMatch(text, /All changes|Turn \d|Revert|Initialize Git|checkpoint/i)
  assert.equal(await panel(app).$('button[aria-haspopup="menu"]').isExisting(), false)
}

const typeChangePath = 'tracked-type.txt'
const oldTypeContent = 'regular file before'
const linkTarget = 'new-target.txt'
const typeChangeRows = [
  ['-', oldTypeContent],
  ['+', linkTarget]
]

async function writeReplacementBaseline(workspace) {
  await writeFile(join(workspace, typeChangePath), `${oldTypeContent}\n`)
  await writeFile(join(workspace, 'file-to-directory'), 'original parent file\n')
  await mkdir(join(workspace, 'directory-to-file'))
  await writeFile(join(workspace, 'directory-to-file/child.txt'), 'original child file\n')
}

async function expectStagedRows(app, path, expected) {
  const file = await expand(app, path, 'staged')
  await file.scrollIntoView({ block: 'center' })
  const visible = await until(async () => {
    const lines = await signedRows(app, path, 'staged')
    return lines.length >= expected.length && lines
  }, `Pierre rows for ${path}`)
  assert.deepEqual(visible, expected)
}

// Git for Windows materializes a mode-120000 entry as a plain file when
// symlink creation is unavailable. Verify the applied index as well as its bytes.
const windows = process.platform === 'win32'
async function stageLink(app, path, target) {
  if (windows) {
    await writeFile(join(app.workspace, path), target)
    const oid = runGit(app.workspace, ['hash-object', '-w', '--stdin'], target).trim()
    git(app, 'update-index', '--add', '--cacheinfo', '120000', oid, path)
  } else {
    await symlink(target, join(app.workspace, path))
    git(app, 'add', path)
  }
}

async function checkAppliedLink(applied, path, target) {
  assert.match(runGit(applied, ['ls-files', '--stage', '--', path]), /^120000 /)
  const link = join(applied, path)
  if (windows) assert.equal(await readFile(link, 'utf8'), target)
  else {
    assert.ok((await lstat(link)).isSymbolicLink())
    assert.equal(await readlink(link), target)
  }
}

async function applyCopiedPatches(app) {
  const applied = await mkdtemp(join(tmpdir(), 'bytebite-code-patch-copy-'))
  try {
    runGit(applied, ['init', '-q'])
    runGit(applied, ['config', 'core.autocrlf', 'false'])
    await writeReplacementBaseline(applied)
    runGit(applied, ['add', '.'])

    await writeFile(join(app.workspace, 'run.sh'), '#!/bin/sh\necho exact\n')
    const layer = windows ? 'staged' : 'untracked'
    if (windows) {
      for (const folder of [applied, app.workspace]) runGit(folder, ['config', 'core.symlinks', 'false'])
      git(app, 'add', '--chmod=+x', 'run.sh')
      await stageLink(app, 'shortcut', 'run.sh')
    } else {
      await chmod(join(app.workspace, 'run.sh'), 0o755)
      await symlink('run.sh', join(app.workspace, 'shortcut'))
    }
    await refresh(app, 2)
    for (const path of ['run.sh', 'shortcut']) {
      await expand(app, path, layer)
      runGit(applied, ['apply', '--index', '-'], await copiedDiff(app, path, layer))
    }
    assert.match(runGit(applied, ['ls-files', '--stage', '--', 'run.sh']), /^100755 /)
    if (!windows) assert.notEqual((await lstat(join(applied, 'run.sh'))).mode & 0o111, 0)
    assert.equal(await readFile(join(applied, 'run.sh'), 'utf8'), '#!/bin/sh\necho exact\n')
    await checkAppliedLink(applied, 'shortcut', 'run.sh')
    await app.appearance('workspace-mode-preserving-copy')
    app.result.assertions.push(
      'Actual OS clipboard patches preserve executable and symlink Git modes when applied in a disposable repository; unavailable counts are not announced as zero'
    )
    if (windows) git(app, 'rm', '--cached', '-f', '--', 'run.sh', 'shortcut')
    await rm(join(app.workspace, 'shortcut'))
    await rm(join(app.workspace, 'run.sh'))

    git(app, 'config', 'diff.srcprefix', 'source tree:')
    git(app, 'config', 'diff.dstprefix', 'destination tree:')
    git(app, 'config', 'diff.noprefix', 'false')
    await rm(join(app.workspace, typeChangePath))
    await stageLink(app, typeChangePath, linkTarget)
    await refresh(app, 1)
    await expectStagedRows(app, typeChangePath, typeChangeRows)
    await app.appearance('workspace-type-change')
    const typePatch = await copiedDiff(app, typeChangePath, 'staged')
    assert.equal(
      typePatch,
      git(
        app,
        'diff',
        '--cached',
        '--no-color',
        '--no-ext-diff',
        '--no-textconv',
        '--no-renames',
        '--src-prefix=a/',
        '--dst-prefix=b/',
        '--',
        typeChangePath
      )
    )
    runGit(applied, ['apply', '--index', '-'], typePatch)
    await checkAppliedLink(applied, typeChangePath, linkTarget)
    app.result.assertions.push(
      'Both tracked type-change sections render and apply from the OS clipboard with configured prefixes'
    )

    git(app, 'config', 'diff.noprefix', 'true')
    await rm(join(app.workspace, 'file-to-directory'))
    await mkdir(join(app.workspace, 'file-to-directory'))
    await writeFile(join(app.workspace, 'file-to-directory/child.txt'), 'replacement child file\n')
    await rm(join(app.workspace, 'directory-to-file'), { recursive: true })
    await writeFile(join(app.workspace, 'directory-to-file'), 'replacement parent file\n')
    git(app, 'add', '-A', '--', 'file-to-directory', 'directory-to-file')
    await refresh(app, 5)

    for (const [path, sign, line] of [
      ['file-to-directory', '-', 'original parent file'],
      ['file-to-directory/child.txt', '+', 'replacement child file'],
      ['directory-to-file/child.txt', '-', 'original child file'],
      ['directory-to-file', '+', 'replacement parent file']
    ]) {
      await expectStagedRows(app, path, [[sign, line]])
      runGit(applied, ['apply', '--index', '-'], await copiedDiff(app, path, 'staged'))
      if (sign === '-') await assert.rejects(lstat(join(applied, path)), { code: 'ENOENT' })
      else assert.equal(await readFile(join(applied, path), 'utf8'), `${line}\n`)
    }
    app.result.assertions.push(
      'Staged file/directory replacements render and apply one exact path at a time with diff.noprefix'
    )
  } finally {
    await rm(applied, { recursive: true, force: true })
  }
}

async function captureTypeChangeFixture(app) {
  const origin = await app.browser.getUrl()
  try {
    await app.browser.url(
      new URL(
        '/fixtures.html?file=components/changes-panel/workspace-changes&state=trackedTypeChange&bare=1&motion=reduced',
        origin
      ).href
    )
    await app.browser.$('[data-fixture-root]').waitForExist({ timeout: 15000 })
    await section(app, typeChangePath, 'staged').waitForDisplayed({ timeout: 15000 })
    await expectStagedRows(app, typeChangePath, typeChangeRows)
    await app.appearance('fixture-workspace-type-change')
  } finally {
    await app.browser.url(origin)
    await app.browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
  }
}

export async function workspaceChanges(app) {
  await app.setup()
  git(app, 'init', '-q')
  git(app, 'config', 'user.name', 'ByteBite Code native fixture')
  git(app, 'config', 'user.email', 'test@example.invalid')
  await writeFile(join(app.workspace, '.gitignore'), '.codex/\nignored.txt\n')
  await writeFile(join(app.workspace, 'same.txt'), 'original\n')
  await writeFile(join(app.workspace, 'deleted.txt'), 'deleted original\n')
  await writeReplacementBaseline(app.workspace)
  git(app, 'add', '.')
  git(app, 'commit', '-qm', 'Native disposable baseline')
  await writeFile(join(app.workspace, 'same.txt'), 'staged\n')
  git(app, 'add', 'same.txt')
  await writeFile(join(app.workspace, 'same.txt'), 'original\n')
  await rm(join(app.workspace, 'deleted.txt'))
  await writeFile(join(app.workspace, 'new.txt'), 'A new workspace file.\n')
  await writeFile(join(app.workspace, 'ignored.txt'), 'ignored\n')
  await app.send('Show actual current workspace changes')
  await app.partial()
  const session = (await app.identity()).session
  const before = await identity(app)
  await app.browser.$('button[aria-label="Show side panel"]').click()
  const chooser = app.browser.$('[data-slot="panel-open-page"]').$('button*=Changes')
  await until(async () => {
    const text = await chooser.getProperty('textContent')
    return text.includes('3 files') && text.includes('3 added, 3 removed')
  }, 'chooser counts distinct paths and both index and worktree edits')
  // New external edits between the two reads must appear in the full panel.
  await writeFile(join(app.workspace, 'binary.bin'), Buffer.from([0, 1, 2]))
  await writeFile(join(app.workspace, 'large.txt'), 'x'.repeat(1024 * 1024 + 1))
  await showChanges(app.browser)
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
  await app.browser.$('[data-slot="panel-tabs"] button[aria-label="New tab"]').click()
  await writeFile(join(app.workspace, 'new.txt'), 'Edited from the Open page\n')
  await app.browser.$('[data-slot="panel-open-page"]').waitForDisplayed()
  await showChanges(app.browser)
  await loaded(app, 6)
  await expand(app, 'new.txt', 'untracked')
  await until(
    async () => (await rows(app, 'new.txt', 'untracked')).includes('Edited from the Open page'),
    'external edit seen on returning to Changes'
  )
  await app.browser.$('button[aria-label="Close side panel"]').click()
  await writeFile(join(app.workspace, 'reopened.txt'), 'Read on reopen\n')
  await showChanges(app.browser)
  await loaded(app, 7)

  // The terminal event refreshes the already-open panel after actual provider file work.
  await app.gate('continue')
  await app.terminal('completed')
  await loaded(app, 8)
  assert.equal(await section(app, 'ordinary.txt', 'untracked').isExisting(), true)
  await app.appearance('workspace-provider-settled')
  app.result.assertions.push(
    'Manual and automatic refresh after external edits, after returning from tools, on reopening the panel and at Turn settlement; wrap toggle and narrow layout'
  )

  await app.close()
  await app.open()
  await app.selectSession(session)
  await showChanges(app.browser)
  await loaded(app, 8)
  await quiet(app)
  app.result.assertions.push('Restart reloads current Git state for the persisted Session')

  const originalWorkspace = app.workspace
  const otherWorkspace = originalWorkspace + '-other'
  await mkdir(otherWorkspace)
  await writeFile(join(otherWorkspace, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  await app.browser.$('button[aria-label="Close side panel"]').click()
  await app.newSession()
  await app.seedProject(otherWorkspace)
  await app.chooseProject(basename(otherWorkspace))
  await app.setup()
  await app.send('Open a different non-Git workspace')
  await app.terminal('completed')
  await showChanges(app.browser)
  await until(
    async () => (await panel(app).getText()).includes('This folder is not a Git repository.'),
    'other Session workspace'
  )
  assert.equal(await section(app, 'same.txt', 'staged').isExisting(), false)
  await app.selectSession(session)
  if (!(await panel(app).isExisting())) await showChanges(app.browser)
  await loaded(app, 8)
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
  // The unavailable state also lists no files, so Retry is shown by the clean state replacing it.
  await panel(app).$('button=Retry').click()
  await until(async () => {
    const text = await panel(app).getText()
    return text.includes('No changes to display') && !text.includes('Workspace folder is unavailable.')
  }, 'Retry re-reads the restored folder as clean')
  await loaded(app, 0)
  await applyCopiedPatches(app)
  app.result.assertions.push(
    'No Git, configured filter, actual Git failure, missing folder, Retry and clean are distinct visible states'
  )
  await captureTypeChangeFixture(app)
}

/** A comment snapshots the selected layer and side. New Git reads and a
 * renderer restart cannot replace that excerpt or submit anything. */
export async function diffComments(app, capture, settle) {
  const { browser } = app
  await app.setup()
  git(app, 'init', '-q')
  git(app, 'config', 'user.name', 'ByteBite Code native fixture')
  git(app, 'config', 'user.email', 'test@example.invalid')
  const path = join(app.workspace, 'same.txt')
  await writeFile(path, 'original\n')
  git(app, 'add', 'same.txt')
  git(app, 'commit', '-qm', 'Baseline')
  await writeFile(path, 'staged\n')
  git(app, 'add', 'same.txt')
  await writeFile(path, 'not selected\n')
  await app.gate('continue')
  await app.send('Prepare the review')
  await app.terminal('completed', { expand: false })
  const { session } = await app.identity()
  const starts = async () =>
    (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
  const draft = () => browser.$('textarea[aria-label="Message"]')
  const pill = () => browser.$('button[aria-label="Preview comment on same.txt · staged · +1"]')
  const body = () => browser.$('textarea[aria-label="Review comment"]')
  await draft().setValue('Check the change')
  await showChanges(browser)
  const trigger = () => browser.$('button[aria-label="Comment on a line in same.txt (Staged)"]')
  await trigger().waitForExist()
  // Exercise the actual mounted diff and its slotted action. The embedded
  // driver does not move a physical mouse over shadow DOM.
  const staged = section(app, 'same.txt', 'staged')
  await until(async () => (await rows(app, 'same.txt', 'staged')).includes('original'), 'staged deletion mounted')
  const hoverRemoved = await browser.execute(() => {
    const file = document.querySelector('[data-change-layer="staged"][data-change-path="same.txt"]')
    const line = file
      .querySelector('diffs-container')
      .shadowRoot.querySelector('[data-line][data-line-type="change-deletion"]')
    if (!line) return false
    line.dispatchEvent(new PointerEvent('pointermove', { bubbles: true, composed: true, pointerType: 'mouse' }))
    return true
  })
  assert.equal(hoverRemoved, true)
  const plus = staged.$('button[aria-label="Add comment"]')
  await plus.waitForDisplayed()
  await plus.click()
  await body().waitForExist()
  await settle(browser)
  assert.match(await browser.$('pre[aria-label="Selected lines"]').getText(), /-original/)
  await browser.keys('Escape')
  await settle(browser)
  await body().waitForExist({ reverse: true })
  const open = async () => {
    await trigger().click()
    await body().waitForExist()
    await settle(browser)
    await browser.$('input[aria-label="Line number"]').setValue('1')
  }
  await open()
  const preview = () => browser.$('pre[aria-label="Selected lines"]')
  await preview().waitForDisplayed()
  assert.match(await preview().getText(), /\+staged/)
  await browser.execute(() => {
    const select = document.querySelector('select[aria-label="Diff side"]')
    select.value = 'deletions'
    select.dispatchEvent(new Event('change', { bubbles: true }))
  })
  await until(async () => (await preview().getText()).includes('-original'), 'removed side has old text')
  await browser.keys('Escape')
  await settle(browser)
  await body().waitForExist({ reverse: true })
  assert.equal(await pill().isExisting(), false)
  await open()
  await body().setValue('Why was this changed?')
  await capture('line-comment')
  await browser.$('button=Add to draft').click()
  await settle(browser)
  await pill().waitForDisplayed()
  assert.equal(await draft().getValue(), 'Check the change')
  await browser.execute(() =>
    document
      .querySelector('textarea[aria-label="Message"]')
      .dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', repeat: true, bubbles: true, cancelable: true }))
  )
  await capture('line-comment-draft')
  await browser.$('button[aria-label="Comment on a line in same.txt (Unstaged)"]').click()
  await body().waitForExist()
  await settle(browser)
  await browser.$('input[aria-label="Line number"]').setValue('1')
  await body().setValue('Remove this comment')
  await browser.$('button=Add to draft').click()
  await settle(browser)
  const other = browser.$('button[aria-label="Remove comment on same.txt · unstaged · +1"]')
  await other.waitForDisplayed()
  await other.click()
  await other.waitForExist({ reverse: true })
  await pill().waitForDisplayed()
  await section(app, 'same.txt', 'unstaged').waitForExist()
  await writeFile(path, 'replacement\n')
  git(app, 'add', 'same.txt')
  await refresh(app)
  await section(app, 'same.txt', 'unstaged').waitForExist({ reverse: true })
  await section(app, 'same.txt', 'staged').waitForExist()
  await app.reload()
  await app.selectSession(session, { expand: false })
  await pill().waitForDisplayed()
  await pill().click()
  await browser.$('[role="dialog"] pre').waitForExist()
  await settle(browser)
  const saved = await browser.$('[role="dialog"] pre').getText()
  assert.match(saved, /\+staged/)
  assert.doesNotMatch(saved, /original|replacement|not selected/)
  await browser.keys('Escape')
  await settle(browser)
  assert.equal((await starts()).length, 1)
  await showChanges(browser)
  await until(async () => (await rows(app, 'same.txt', 'staged')).includes('replacement'), 'refreshed diff mounted')
  // An unchanged patch should keep its scroll and selection when the composer turns busy.
  const diff = '[data-change-layer="staged"][data-change-path="same.txt"] diffs-container'
  await browser.execute((selector) => document.querySelector(selector).setAttribute('data-before-send', ''), diff)
  await browser.$('button[aria-label="Send"]').click()
  await until(async () => (await starts()).length === 2, 'one explicit follow-up')
  assert.ok(await browser.$(diff + '[data-before-send]').isExisting(), 'sending keeps the open diff mounted')
  await app.terminal('completed', { expand: false })
  const records = await starts()
  assert.equal(records.length, 2)
  const input = records[1].message.params.input
  assert.equal(input.length, 1)
  assert.match(
    input[0].text,
    /Check the change[\s\S]*same\.txt \(staged, section 1, \+1\)[\s\S]*Why was this changed\?[\s\S]*\+staged/
  )
  assert.doesNotMatch(input[0].text, /not selected|original|replacement|Remove this comment/)
  assert.equal(await pill().isExisting(), false)
  app.result.assertions.push(
    'Choosing either side, canceling, adding and previewing a snapshot, refreshing and reloading made no new request. One explicit Send carried the original added line, layer, draft and comment only.'
  )
}
