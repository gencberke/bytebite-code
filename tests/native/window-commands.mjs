import assert from 'node:assert/strict'
import { pressCloseShortcut } from './app-quit.mjs'
import { until } from './codex-app.mjs'
import { bringToFront, hostWindow, pageWindow } from './window-visibility.mjs'

const prompt = 'Add a comment to src/a.ts.'
const mod = process.platform === 'darwin' ? 'Meta' : 'Control'

/**
 * GEN-348: the ways through the window that need no mouse, over one Session that waits for an
 * approval. The palette runs actions, New session names what waits, and an archive can be undone.
 */
export async function windowCommands(app, { shot }) {
  const { browser } = app
  const composer = () => browser.$('textarea[aria-label="Message"]')
  const press = (key) => browser.keys([mod, key])
  const palette = () => browser.$('[data-slot="command-input"]')
  const tabs = () => browser.$$('[data-slot="session-tab"]').length
  const openSession = () => browser.$('[data-session-id]')
  /** Opens the palette, types and waits for the one action the words name. */
  const run = async (query, label) => {
    await press('k')
    await palette().waitForDisplayed()
    await palette().setValue(query)
    const item = browser.$('[data-slot="command-item"][data-selected="true"]')
    await until(
      async () => (await item.isExisting()) && (await item.getText()).startsWith(label),
      `${label} is offered`
    )
    await browser.keys('Enter')
    await palette().waitForExist({ reverse: true })
  }

  await app.setup()
  await app.send(prompt)
  await app.partial()
  await app.approval()
  const waiting = await openSession().getAttribute('data-session-id')

  // New session says that something waits, and the shortcut goes there.
  await press('n')
  const greeting = browser.$('[data-slot="new-session"]').$('button=1 session needs you')
  await greeting.waitForDisplayed()
  await shot(app, 'commands-greeting', { keepFocus: true })
  await press('j')
  await openSession().waitForExist()
  assert.equal(await openSession().getAttribute('data-session-id'), waiting)

  // A tab opens beside the open one and closes back to it. Closing a tab stops nothing.
  await press('t')
  await browser.$('[data-slot="new-session"]').waitForDisplayed()
  assert.equal(await tabs(), 2)
  await press('w')
  await until(async () => (await tabs()) === 1, 'one tab is left')
  await openSession().waitForExist()
  assert.equal(await openSession().getAttribute('data-session-id'), waiting)
  assert.ok(await browser.$('[aria-label="Approval request"]').isDisplayed())

  // The palette: recent Sessions with a few actions, all actions, then ones that run.
  await press('k')
  await palette().waitForDisplayed()
  await browser.$('[data-slot="command-item"]').waitForDisplayed()
  await shot(app, 'commands-palette', { keepFocus: true })
  await palette().setValue('>')
  await browser.$('[data-value="action:stop-turn"]').waitForExist()
  await shot(app, 'commands-actions', { keepFocus: true })
  await browser.keys('Escape')
  await palette().waitForExist({ reverse: true })
  const dark = () => browser.execute(() => document.documentElement.classList.contains('dark'))
  await run('dark theme', 'Use the dark theme')
  await until(dark, 'the saved theme is dark')
  await run('match system', 'Match the system theme')
  await run('providers', 'Providers')
  await browser.$('[data-slot="settings-page"]').waitForDisplayed()
  assert.equal(await browser.$('[data-slot="settings-page"] h1').getText(), 'Providers')
  await browser.keys('Escape')
  await browser.$('[data-slot="settings-page"]').waitForExist({ reverse: true })
  await run('keyboard', 'Keyboard shortcuts')
  await browser.$('h2=Keyboard shortcuts').waitForDisplayed()
  await shot(app, 'commands-shortcuts', { keepFocus: true })
  await browser.keys('Escape')
  await browser.$('h2=Keyboard shortcuts').waitForExist({ reverse: true })

  await app.choose('Run once')
  await app.gate('resolution')
  await app.terminal('completed', { expand: false })

  // The up arrow in the empty box brings the last message back.
  await composer().click()
  await browser.keys('ArrowUp')
  assert.equal(await composer().getValue(), prompt)
  await shot(app, 'commands-recall', { keepFocus: true })
  await browser.keys([mod, 'a'])
  await browser.keys('Backspace')
  assert.equal(await composer().getValue(), '')

  // Archive from the palette, then Undo opens the same Session again.
  await run('> archive', 'Archive')
  const undo = browser.$('button=Undo')
  const row = browser.$(`[data-session-row-id="${waiting}"]`)
  await undo.waitForDisplayed()
  await browser.$('[data-slot="new-session"]').waitForDisplayed()
  assert.equal(await row.isExisting(), false)
  await shot(app, 'commands-undo', { keepFocus: true })
  await undo.click()
  await openSession().waitForExist()
  assert.equal(await openSession().getAttribute('data-session-id'), waiting)
  assert.ok(await row.isExisting())
  await undo.waitForExist({ reverse: true })

  // The system also binds this key to closing the window. The page takes it while two tabs are
  // open and leaves it to the system with one.
  let systemKey = 'Not covered here: Mod+W as a key press of the system.'
  if (process.platform === 'darwin') {
    await bringToFront(app)
    await press('t')
    await until(async () => (await tabs()) === 2, 'a second tab')
    await pressCloseShortcut(app.control)
    await until(async () => (await tabs()) === 1, 'the pressed key closes the tab')
    assert.equal((await pageWindow(browser)).visibility, 'visible', 'the window stays open')
    await pressCloseShortcut(app.control)
    await until(async () => (await pageWindow(browser)).visibility === 'hidden', 'the pressed key closes the window')
    await hostWindow(app.control, 'reopen')
    await until(async () => (await pageWindow(browser)).visibility === 'visible', 'the window is back')
    systemKey = 'A pressed Command-W closed the second tab and kept the window; with one tab it closed the window.'
  }

  app.result.assertions.push(
    'New session named the waiting Session and Mod+J opened it; Mod+T and Mod+W opened and closed a tab without stopping its Turn; the palette listed actions, changed the saved theme, opened a Settings page and the shortcut list; the up arrow brought the last message back; and Undo restored and reopened an archived Session.',
    systemKey
  )
}
