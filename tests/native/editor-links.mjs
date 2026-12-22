import { chooseSetting } from './steps/settings-steps.mjs'
import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { until } from './codex-app.mjs'

const windows = process.platform === 'win32'
const target = windows ? 'specs/field notes-phase#draft.txt' : 'specs/field notes:phase#draft.txt'
const position = ':7:3'

/** The external Codex peer only supplies genuine assistant Markdown. The host launches System. */
export async function editorLinks(app, capture) {
  const { browser } = app
  const pick = (label) => browser.$(`button[aria-label="Preferred editor, ${label}"]`)
  const chosen = () =>
    browser.execute(async () => {
      const snapshot = await window.__TAURI_INTERNALS__.invoke('read_settings')
      return snapshot.settings.find((setting) => setting.key === 'editor')?.value
    })
  const select = async (label, value) => {
    await chooseSetting(browser, 'Preferred editor', label)
    await until(async () => (await chosen()) === value, `saved editor: ${label}`)
    await browser.$('[data-save-status="saved"]').waitForDisplayed()
    await pick(label).waitForDisplayed()
  }
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=General').click()
  await pick('Default app').waitForDisplayed()
  await select('VS Code', 'vscode')
  await select('Default app', 'system')
  await browser.$('button[aria-label="Open file links in, Side panel"]').waitForDisplayed()
  await chooseSetting(browser, 'Open file links in', 'Preferred editor')
  await until(async () => {
    const saved = await browser.execute(async () => {
      const snapshot = await window.__TAURI_INTERNALS__.invoke('read_settings')
      return snapshot.settings.find((setting) => setting.key === 'general.fileLinkTarget')?.value
    })
    return saved === 'editor'
  }, 'file links open in the editor')
  await browser.$('[data-save-status="saved"]').waitForDisplayed()
  await browser.$('button[aria-label="Close settings"]').click()

  await app.setup()
  await app.send('Show the positioned file references')
  // This scripted peer supplies a genuine approval before its final Markdown.
  await app.approval()
  await app.choose('Run once')
  await app.gate('resolution')
  await app.terminal('completed')
  const suffix = ' in your editor'
  const link = browser.$(`button[aria-label="Open ${target}, line 7, column 3${suffix}"]`)
  await link.waitForDisplayed()
  assert.equal(await browser.$(`button[aria-label="Open README.md, line 5${suffix}"]`).isEnabled(), true)
  const reply = browser.$('[data-slot="assistant-message"]')
  assert.equal(await reply.$('a=Documentation').getAttribute('href'), 'https://example.invalid/guide')
  assert.equal(await reply.$('a=Blocked').isExisting(), false)

  await link.click()
  const error = browser.$('[data-slot="editor-attempt"][data-editor-status="error"]')
  await error.waitForDisplayed()
  assert.match(await error.getText(), /find or access the referenced file/)
  assert.ok((await error.getText()).includes(target + position))
  await capture('editor-missing-file')

  const file = join(app.workspace, target)
  await mkdir(dirname(file), { recursive: true })
  await writeFile(file, 'Disposable editor acceptance fixture\n'.repeat(10))
  await error.$('button=Retry editor').click()
  const result = browser.$('[data-slot="editor-attempt"][data-editor-status="success"]')
  await result.waitForDisplayed({ timeout: 12000 })
  assert.match(
    await result.getText(),
    windows ? /Windows cannot pass it a line or column/ : /macOS cannot pass it a line or column/
  )
  assert.ok((await result.getText()).includes(target + position))
  await capture('editor-system-position')
  assert.equal(await chosen(), 'system')
  app.result.assertions.push(
    'General saved the chosen editor. An encoded relative path and basename line link rendered as file actions. The real host reported a missing target, and Retry launched the exact file with System and explained the position limitation. Web and blocked protocols retained their normal treatment.'
  )
}
