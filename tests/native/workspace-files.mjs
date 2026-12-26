import assert from 'node:assert/strict'
import { mkdir, rm, symlink, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import { showChanges, until } from './codex-app.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'

const codePath = 'src/nested/hello.ts'
const positionedCodePath = 'src/notes.ts'
// A colon names an alternate stream on NTFS. Keep the space and encoded hash.
const windows = process.platform === 'win32'
const linkPath = windows ? 'specs/field notes-phase#draft.txt' : 'specs/field notes:phase#draft.txt'
const codeLines = Array.from({ length: 30 }, (_, i) =>
  i % 2 === 0 && i !== 6 ? `// Example ${i + 1}` : `export const example${i + 1}: number = ${i + 1}`
)
const png = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGOwi6wAAAHoARBc+Oq2AAAAAElFTkSuQmCC',
  'base64'
)

async function prepareWorkspace(workspace) {
  for (const path of [dirname(codePath), dirname(linkPath), 'docs/reading', 'apps/desktop', 'assets'])
    await mkdir(join(workspace, path), { recursive: true })
  const write = (path, content) => writeFile(join(workspace, path), content)
  await Promise.all([
    write('README.md', 'Private root body'),
    write('apps/desktop/README.md', 'Private nested body'),
    write('docs/Read me (first).md', 'Private document body'),
    write('docs/reading/index.md', 'Reading index'),
    write(codePath, codeLines.join('\n')),
    write(positionedCodePath, codeLines.join('\n')),
    write(
      'docs/notes.md',
      '# Workspace notes\n\n- First note\n- Second note\n\n![External](https://example.invalid/blocked.png)\n'
    ),
    write('assets/sample.png', png),
    write('binary.bin', Buffer.from([0, 1, 2, 0, 255])),
    write('large.txt', 'A line in the plain-text workspace preview.\n'.repeat(30000)),
    write('.gitignore', '.codex/\nignored.log\n' + (windows ? '/shortcut\n' : '')),
    write('ignored.log', 'Ignored workspace log\n'),
    write('removed.txt', 'This tracked file will be deleted.\n'),
    write(linkPath, Array.from({ length: 12 }, (_, i) => `Field note ${i + 1}`).join('\n')),
    windows
      ? symlink(join(workspace, 'docs'), join(workspace, 'shortcut'), 'junction')
      : symlink('docs/notes.md', join(workspace, 'shortcut'))
  ])
  commitWorkspaceBaseline(workspace)
  await write(codePath, codeLines.join('\n').replace('// Example 1', '// Modified workspace example'))
  await rm(join(workspace, 'removed.txt'))
}

const fileViewer = '[data-slot="file-viewer"]'
const panelTab = (id) => `[data-slot="panel-tabs"] button[data-panel-tab=${JSON.stringify(id)}]`
const pathTab = (path) => `[data-slot="panel-tabs"] button[data-panel-tab][title=${JSON.stringify(path)}]`
const tree = '[role="tree"]'

async function openTreePath(browser, ...parts) {
  const files = browser.$(panelTab('files'))
  if ((await files.getAttribute('aria-current')) !== 'page') await files.click()
  for (const [index, name] of parts.entries()) {
    const row = treeRow(browser, name)
    await row.waitForDisplayed()
    if (index === parts.length - 1 || (await row.getAttribute('aria-expanded')) !== 'true') await row.click()
  }
}

const treeRow = (browser, name) => browser.$(tree).$(`[role="treeitem"][title="${name}"]`)

async function displayedFile(browser, path) {
  await browser.$(`${pathTab(path)}[aria-current="page"]`).waitForDisplayed()
  const viewer = browser.$(fileViewer)
  await viewer.$(`[title=${JSON.stringify(path)}]`).waitForDisplayed()
  return viewer
}

export async function workspaceFiles(app, capture) {
  try {
    await exerciseWorkspaceFiles(app, capture)
  } finally {
    // The evidence copier cannot recreate a Windows junction as a symlink.
    if (windows) await rm(join(app.workspace, 'shortcut'), { force: true })
  }
}

async function exerciseWorkspaceFiles(app, capture) {
  const { browser, workspace } = app
  await prepareWorkspace(workspace)
  await app.setup()
  const message = () => browser.$('textarea[aria-label="Message"]')
  const options = () => browser.$$('[role="option"][aria-label]')
  await message().setValue('Compare @read')
  const option = (path) => browser.$(`[role="option"][aria-label="${path}"]`)
  await option('apps/desktop/README.md').waitForDisplayed()
  assert.equal(await message().isFocused(), true)
  await capture('workspace-mentions')
  const nested = option('apps/desktop/README.md')
  const count = (await options()).length
  for (let step = 0; step < count && (await nested.getAttribute('aria-selected')) !== 'true'; step++) {
    await browser.keys('ArrowDown')
  }
  assert.equal(await nested.getAttribute('aria-selected'), 'true')
  await browser.keys('Enter')
  assert.equal(await message().getValue(), 'Compare [README.md](apps/desktop/README.md) ')
  assert.equal((await options()).length, 0)
  assert.equal(
    (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length,
    0
  )
  await message().setValue('Show the positioned workspace file references @field')
  const picked = option(linkPath)
  await picked.waitForDisplayed()
  await picked.click()
  const prompt = `Show the positioned workspace file references [${basename(linkPath)}](${encodeURIComponent(linkPath).replace('%2F', '/')}) `
  assert.equal(await message().getValue(), prompt)
  await browser.$('button[aria-label="Send"]').click()
  await app.approval()
  await app.choose('Run once')
  await app.gate('resolution')
  await app.terminal('completed', { expand: false })
  const { session } = await app.identity()
  const starts = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
  assert.equal(starts.length, 1)
  const input = starts[0].message.params.input
  assert.equal(input.length, 1)
  assert.equal(input[0].type, 'text')
  assert.equal(input[0].text.trim(), prompt.trim())
  await message().setValue('Compare @read')
  await option('docs/Read me (first).md').waitForDisplayed()
  await capture('session-mentions')
  await browser.execute(() =>
    document.activeElement.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'f',
        metaKey: /Mac/.test(navigator.platform),
        ctrlKey: !/Mac/.test(navigator.platform),
        bubbles: true,
        cancelable: true
      })
    )
  )
  const find = browser.$('[data-slot="session-find"] input')
  await find.waitForDisplayed()
  await browser.keys('Escape')
  await find.waitForExist({ reverse: true })
  assert.equal(await message().getValue(), 'Compare @read')
  assert.equal(await message().isFocused(), true, 'Escape returns from Find to the draft')
  await option('docs/Read me (first).md').waitForDisplayed()
  await browser.keys('Escape')
  await until(async () => (await options()).length === 0, 'Escape dismisses the file list')
  assert.equal(await message().getValue(), 'Compare @read')
  await message().clearValue()
  app.result.assertions.push(
    'New and saved Sessions list real workspace files. Arrow/Enter and pointer choices preserve relative links. Send delivered a single text input, no attachment or file body.'
  )

  await browser.$('button[aria-label="Show side panel"]').click()
  const chooser = browser.$('[data-slot="panel-open-page"]')
  await chooser.waitForDisplayed()
  const changes = chooser.$('button*=Changes')
  await changes.waitForDisplayed()
  await until(async () => (await changes.getText()).includes('3 files'), 'Changes tile shows the settled file count')
  const files = chooser.$('button*=Files')
  await until(async () => (await files.getText()).includes(basename(workspace)), 'Files tile names the workspace')
  await files.moveTo()
  await browser.execute(() => document.activeElement?.blur())
  await until(
    () =>
      browser.execute(
        () =>
          ![...document.querySelectorAll('[role="tooltip"]')].some(
            (tooltip) => tooltip.textContent.includes('Hide side panel') && tooltip.getClientRects().length
          )
      ),
    'side panel tooltip clears'
  )
  await capture('workspace-files-open-page')
  await files.click()
  await browser.$(tree).waitForDisplayed()
  await openTreePath(browser, 'src')
  await openTreePath(browser, 'nested')
  for (const folder of ['src', 'nested'])
    await treeRow(browser, folder).$('[title="Contains changes"]').waitForDisplayed()
  for (const [name, status, mark] of [
    ['hello.ts', 'Modified', 'M'],
    ['removed.txt', 'Deleted', 'D']
  ]) {
    const decoration = treeRow(browser, name).$(`[title="${status}"]`)
    await decoration.waitForDisplayed()
    assert.match(await decoration.getText(), new RegExp(`^${mark}`))
  }
  const shortcut = treeRow(browser, 'shortcut')
  assert.match(await shortcut.getText(), /Unavailable/)
  assert.equal(await shortcut.getAttribute('aria-disabled'), 'true')
  const ignored = treeRow(browser, 'ignored.log')
  await ignored.waitForDisplayed()
  assert.match(await ignored.getProperty('textContent'), /, ignored/)
  await capture('workspace-files-tree')
  for (const title of ['Changes', 'Subagents']) {
    await browser.$('[data-slot="panel-tabs"] button[aria-label="New tab"]').click()
    await browser
      .$('[data-slot="panel-open-page"]')
      .$('button*=' + title)
      .click()
    await browser.$(panelTab(title.toLowerCase())).waitForDisplayed()
  }
  await browser.$(panelTab('files')).click()
  await treeRow(browser, 'hello.ts').waitForDisplayed()
  await capture('workspace-files-tools')
  for (const title of ['Subagents', 'Changes']) {
    await browser.$(panelTab(title.toLowerCase())).click()
    await browser.$(`button[aria-label="Close ${title}"]`).click()
  }
  await browser.$(panelTab('files')).click()
  const treeSearch = browser.$('input[aria-label="Find a file"]')
  await treeSearch.setValue('reading/index')
  await browser.$('[data-file-result="docs/reading/index.md"]').waitForDisplayed()
  await capture('workspace-files-find')
  await treeSearch.click()
  await browser.keys('Enter')
  await displayedFile(browser, 'docs/reading/index.md')
  await browser.$(panelTab('files')).click()
  await browser.$('[data-file-result="docs/reading/index.md"]').waitForDisplayed()
  await browser.$('input[aria-label="Find a file"]').click()
  await browser.keys('Escape')
  await treeRow(browser, 'hello.ts').waitForDisplayed()
  await browser.$(pathTab('docs/reading/index.md')).click()
  await browser.$('button[aria-label="Close index.md"]').click()
  await browser.$(panelTab('files')).click()

  // Measure in WebKit from the actual activation to the first frame with the complete file.
  // WebDriver's wait for the tab title can return a polling interval after that frame.
  await browser.execute(() => {
    const measure = (event) => {
      if (!event.target.closest?.('[role="treeitem"][title="hello.ts"]')) return
      document.removeEventListener('click', measure, true)
      const start = performance.now()
      const observe = () => {
        const root = document.querySelector('[data-slot="file-viewer"] diffs-container')?.shadowRoot
        if (root?.querySelector('[data-line="30"]')) window.__firstCodePreviewMs = performance.now() - start
        else if (performance.now() - start < 15000) requestAnimationFrame(observe)
      }
      requestAnimationFrame(observe)
    }
    document.addEventListener('click', measure, true)
  })
  await openTreePath(browser, 'hello.ts')
  const code = await displayedFile(browser, codePath)
  const renderedLines = await until(
    () =>
      browser.execute(() => {
        const root = document.querySelector('[data-slot="file-viewer"] diffs-container')?.shadowRoot
        const rows = [...(root?.querySelectorAll('[data-line]') ?? [])].map((line) => Number(line.dataset.line))
        return rows.includes(30) && rows
      }),
    'Pierre renders the entire 30-line TypeScript file'
  )
  const firstCodePreviewMs = await until(
    () => browser.execute(() => window.__firstCodePreviewMs),
    'the first animation frame with the complete file'
  )
  app.result.firstCodePreviewMs = Math.round(firstCodePreviewMs)
  assert.deepEqual(
    renderedLines,
    codeLines.map((_, i) => i + 1)
  )
  const wrap = code.$('button[aria-label="Wrap lines"]')
  assert.equal(await wrap.getAttribute('aria-pressed'), 'false')
  await wrap.click()
  await until(async () => (await wrap.getAttribute('aria-pressed')) === 'true', 'code wrapping enabled')
  await capture('workspace-files-code')

  await openTreePath(browser, 'docs', 'notes.md')
  const markdown = await displayedFile(browser, 'docs/notes.md')
  await markdown.$('button[aria-label="Preview Markdown"]').click()
  await markdown.$('h3=Workspace notes').waitForDisplayed()
  assert.deepEqual(await markdown.$$('li').map((item) => item.getText()), ['First note', 'Second note'])
  assert.match(await markdown.getText(), /External/)
  assert.equal(await markdown.$('img[src^="http"]').isExisting(), false)
  await capture('workspace-files-markdown')

  await openTreePath(browser, 'assets', 'sample.png')
  const image = await displayedFile(browser, 'assets/sample.png')
  await until(
    () => browser.execute(() => document.querySelector('[data-slot="file-viewer"] img')?.naturalWidth > 0),
    'PNG decoded in the file viewer'
  )
  assert.match(await image.$('figcaption').getText(), /1 × 1/)
  await capture('workspace-files-image')
  await image.$('button[aria-label="Open image: sample.png"]').click()
  await until(
    () => browser.execute(() => document.querySelector('[role="dialog"] img[alt="sample.png"]')?.naturalWidth === 1),
    'the zoom dialog decodes the same PNG'
  )
  await browser.keys('Escape')
  await browser.$('[role="dialog"] img[alt="sample.png"]').waitForExist({ reverse: true })

  await openTreePath(browser, 'binary.bin')
  const binary = await displayedFile(browser, 'binary.bin')
  await until(async () => (await binary.getText()).includes('Binary file,'), 'binary file notice')
  await openTreePath(browser, 'large.txt')
  const large = await displayedFile(browser, 'large.txt')
  await until(async () => (await large.$('[role="status"]').getText()).includes('as plain text'), 'large-file banner')
  await capture('workspace-files-large')

  const link = browser.$(`button[aria-label="Open ${linkPath}, line 7, column 3 in the side panel"]`)
  await link.click()
  await displayedFile(browser, linkPath)
  await until(
    () =>
      browser.execute(() => {
        const root = document.querySelector('[data-slot="file-viewer"] diffs-container')?.shadowRoot
        return root?.querySelector('[data-line="7"][data-selected-line]')?.textContent.includes('Field note 7')
      }),
    'assistant link highlights line 7'
  )
  assert.equal(await browser.$('[data-slot="editor-attempt"]').isExisting(), false)

  await browser.$(`button[aria-label="Open ${positionedCodePath}, line 7 in the side panel"]`).click()
  await displayedFile(browser, positionedCodePath)
  await until(
    () =>
      browser.execute(() => {
        const root = document.querySelector('[data-slot="file-viewer"] diffs-container')?.shadowRoot
        const line = root?.querySelector('[data-line="7"][data-selected-line]')
        return Boolean(
          line?.textContent.includes('example7') &&
          line.querySelector('span[style*="--syntax-keyword"]') &&
          root.querySelector('[data-column-number="7"][data-selected-line]')
        )
      }),
    'Pierre renders syntax tokens and highlights the positioned line and gutter'
  )
  await capture('workspace-files-code-positioned')

  await browser.$('[data-slot="panel-tabs"] button[aria-label="New tab"]').click()
  // The original chooser was unmounted when we opened the Files tab.
  const reopened = browser.$('[data-slot="panel-open-page"]')
  const search = reopened.$('input[aria-label="Search files"]')
  await search.waitForDisplayed()
  assert.doesNotMatch(await reopened.getText(), /Recent files|notes\.md|Open|0 done/)
  await capture('workspace-files-new-tab')
  await search.setValue(windows ? 'docs\\notes.md' : 'notes.md')
  await until(async () => (await reopened.$$('span[title]')).length === 1, 'filter recent and loaded paths')
  await browser.keys('Enter')
  await displayedFile(browser, 'docs/notes.md')
  await browser.$('[data-slot="panel-tabs"] button[aria-label="New tab"]').click()
  await showChanges(browser)
  const change = browser.$('[data-slot="changes-panel"] [data-change-path="approved.txt"]')
  await change.waitForDisplayed()
  await change.$('button[aria-label="Open approved.txt"]').click()
  await displayedFile(browser, 'approved.txt')

  const tabIds = (driver) =>
    driver.$$('[data-slot="panel-tabs"] button[data-panel-tab]').map((tab) => tab.getAttribute('data-panel-tab'))
  const expectedTabs = [
    'files',
    ...[codePath, 'docs/notes.md', 'assets/sample.png', 'binary.bin', 'large.txt', linkPath, positionedCodePath].map(
      (path) => `file:${path}`
    ),
    'changes',
    'file:approved.txt'
  ]
  assert.deepEqual(await tabIds(browser), expectedTabs)
  await app.close()
  await app.open()
  await app.selectSession(session, { expand: false })
  await displayedFile(app.browser, 'approved.txt')
  await until(
    () =>
      app.browser.execute(() => {
        const root = document.querySelector('[data-slot="file-viewer"] diffs-container')?.shadowRoot
        return root?.querySelector('[data-line="1"]')?.textContent.trimEnd() === 'approved'
      }),
    'restored active file reopens its real contents'
  )
  assert.deepEqual(await tabIds(app.browser), expectedTabs)
  app.result.assertions.push(
    'Files shows real Git decorations and unavailable links; previews code, inert Markdown images, a decoded PNG, binary and large text; opens positioned assistant links and Changes rows in tabs; restores the ordered tabs and active file after restart.'
  )
}
