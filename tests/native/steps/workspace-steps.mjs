/**
 * Reusable, realistic user-level step primitives for Workspace Files,
 * Markdown Source/Preview, DOM preservation across focus & tab switches,
 * and Git Changes panel interactions.
 *
 * ANTI-MANIPULATION CONTRACT:
 * - Prepares a real temporary Git repository with real tracked files on disk.
 * - Drives only real visible controls (`Show side panel`, `Files`, `Changes`,
 *   tree rows, `Preview`, `Source`, `Refresh changes`).
 * - Asserts real DOM identity (`preBefore === preAfter`), rendered headings/tables,
 *   and real diff entries produced by the Rust engine reading Git on disk.
 */
import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from '../codex-app.mjs'
import { commitWorkspaceBaseline } from '../workspace-changes.mjs'

const PANEL_TAB = (id) => `[data-slot="panel-tabs"] button[data-panel-tab=${JSON.stringify(id)}]`
const PATH_TAB = (path) => `[data-slot="panel-tabs"] button[data-panel-tab][title=${JSON.stringify(path)}]`

/**
 * Seed a disposable Git workspace with a rich Markdown document and a tracked
 * source file so Files, Markdown Preview, and Git Changes can all be exercised
 * honestly against real files on disk.
 */
export async function seedRealisticGitWorkspace(workspace) {
  await mkdir(join(workspace, 'docs'), { recursive: true })
  await mkdir(join(workspace, 'src'), { recursive: true })

  const markdown = [
    '# Daily Driver Architecture Notes',
    '',
    'A realistic workspace document with headings, GFM tables, and fenced code blocks.',
    '',
    '| Domain | Evidence | Status |',
    '| --- | --- | --- |',
    '| Workspace Files | Real WebKit + Rust IPC | Verified |',
    '| Workspace Changes | Real Git diff | Verified |',
    '',
    '```ts',
    'export function verifyTruth(value: boolean): string {',
    "  return value ? 'verified' : 'failed'",
    '}',
    '```',
    ''
  ].join('\n')

  await writeFile(join(workspace, 'docs', 'guide.md'), markdown, 'utf8')
  await writeFile(
    join(workspace, 'src', 'app.ts'),
    ['export const version = 1', 'export const status = "initial"', ''].join('\n'),
    'utf8'
  )
  commitWorkspaceBaseline(workspace)
}

/**
 * Open the side panel, open `docs/guide.md` in Source view, switch to Markdown
 * Preview, verify rendered elements, churn window focus and the `Changes` tab,
 * and assert the rendered `<pre>` element survives window focus without remounting.
 */
export async function verifyFilesAndMarkdownPreviewFlow(app, { filePath = 'docs/guide.md' } = {}) {
  const { browser } = app
  const parts = filePath.split('/')

  // Open side panel -> Files.
  const openPage = browser.$('[data-slot="panel-open-page"]')
  const filesTab = browser.$(PANEL_TAB('files'))
  if (!(await filesTab.isExisting()) && !(await openPage.isExisting())) {
    await browser.$('button[aria-label="Show side panel"]').click()
    await until(async () => (await openPage.isExisting()) || (await filesTab.isExisting()), 'side panel opened')
  }
  if (await openPage.isExisting()) {
    await openPage.$('button*=Files').click()
  } else if ((await filesTab.getAttribute('aria-current')) !== 'page') {
    await filesTab.click()
  }

  await browser.$('[role="tree"]').waitForDisplayed({ timeout: 15000 })
  for (const [index, segment] of parts.entries()) {
    const row = browser.$('[role="tree"]').$(`[role="treeitem"][title="${segment}"]`)
    await row.waitForDisplayed({ timeout: 15000 })
    if (index === parts.length - 1 || (await row.getAttribute('aria-expanded')) !== 'true') {
      await row.click()
    }
  }

  // Wait for Source viewer to show the real file.
  await browser.$(`${PATH_TAB(filePath)}[aria-current="page"]`).waitForDisplayed({ timeout: 15000 })
  const viewer = browser.$('[data-slot="file-viewer"]')
  await viewer.$(`[title=${JSON.stringify(filePath)}]`).waitForDisplayed({ timeout: 15000 })

  // Switch to Preview and verify real Markdown rendering (headings, table, code).
  await viewer.$('button[aria-label="Preview Markdown"]').waitForDisplayed({ timeout: 15000 })
  await viewer.$('button[aria-label="Preview Markdown"]').click()
  await viewer.$('[data-slot="chat-markdown"]').waitForDisplayed({ timeout: 15000 })
  const rendered = await browser.execute(() => {
    const root = document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"]')
    return {
      heading: root?.querySelector('h1, h2, h3, h4')?.textContent?.trim() ?? null,
      tables: root?.querySelectorAll('table').length ?? 0,
      codeBlocks: root?.querySelectorAll('pre').length ?? 0
    }
  })
  assert.equal(rendered.heading, 'Daily Driver Architecture Notes', 'Markdown heading rendered truthfully')
  assert.ok(rendered.tables >= 1, 'Markdown GFM table rendered')
  assert.ok(rendered.codeBlocks >= 1, 'Markdown fenced code block rendered')

  // Focus churn: verify our performance fix preserves the rendered <pre> DOM node across window focus.
  const preservedAcrossFocus = await browser.executeAsync((done) => {
    const preBefore = document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"] pre')
    window.dispatchEvent(new Event('focus'))
    setTimeout(() => {
      const preAfter = document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"] pre')
      done(Boolean(preBefore) && preBefore === preAfter)
    }, 350)
  })
  assert.equal(preservedAcrossFocus, true, 'Markdown preview DOM must not remount on window focus')

  // Open Changes in the side panel tab strip (via existing tab or '+' New tab), then return to the Markdown tab.
  await openChangesTab(browser)
  await browser.$('[data-slot="changes-panel"]').waitForDisplayed({ timeout: 15000 })
  await browser.$(PATH_TAB(filePath)).click()
  await viewer.$('[data-slot="chat-markdown"]').waitForDisplayed({ timeout: 15000 })

  return { rendered, preservedAcrossFocus }
}

/** Open or activate the real `Changes` tab inside an already-open side panel. */
async function openChangesTab(browser) {
  const existing = browser.$(PANEL_TAB('changes'))
  if (await existing.isExisting()) {
    if ((await existing.getAttribute('aria-current')) !== 'page') await existing.click()
    return
  }
  await browser.$('nav[aria-label="Side panel tabs"] + button').click()
  const chooser = browser.$('[data-slot="panel-open-page"]')
  await chooser.waitForDisplayed({ timeout: 15000 })
  await chooser.$('button*=Changes').click()
}

/**
 * Make a real edit to a tracked file on disk, switch to the `Changes` panel,
 * click real `Refresh changes`, and verify the engine reports the edited file.
 */
export async function verifyRealGitEditShowsInChangesPanel(app, { filePath = 'src/app.ts' } = {}) {
  const { browser, workspace } = app

  await writeFile(
    join(workspace, filePath),
    ['export const version = 2', 'export const status = "updated-by-holistic-journey"', ''].join('\n'),
    'utf8'
  )

  await openChangesTab(browser)
  await browser.$('[data-slot="changes-panel"]').waitForDisplayed({ timeout: 15000 })

  const refreshButton = browser.$('button[aria-label="Refresh changes"]')
  await refreshButton.waitForDisplayed({ timeout: 15000 })
  const settled = async () => (await refreshButton.getAttribute('aria-busy')) !== 'true'
  await until(settled, 'Refresh changes button settled')
  await refreshButton.click()

  await until(
    async () =>
      (await browser.$(`[data-slot="changes-panel"] [data-change-path=${JSON.stringify(filePath)}]`).isExisting()) &&
      (await settled()),
    `Changes panel shows real working-tree edit for ${filePath}`,
    15000
  )

  const changeCount = (await browser.$$('[data-slot="changes-panel"] [data-change-path]')).length
  assert.ok(changeCount >= 1, 'Changes panel lists at least one real modified file')
  return { filePath, changeCount }
}
