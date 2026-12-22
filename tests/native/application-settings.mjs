import assert from 'node:assert/strict'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { until, waitForHistoryContent } from './codex-app.mjs'

/** A real settings save, Quit/relaunch, and recovery from a failed SQLite write. */
export async function applicationSettings(app, capture) {
  const autoLabel = 'Continue interrupted turns automatically'
  const navigate = async (page) => {
    const { browser } = app
    if (!(await browser.$('[data-slot="settings-page"]').isExisting()))
      await browser.$('button[aria-label="Settings"]').click()
    await browser.$('aside[aria-label="Settings pages"]').$(`button=${page}`).click()
    await browser.$(`h1=${page}`).waitForDisplayed()
  }
  const closeSettings = () => app.browser.$('button[aria-label="Close settings"]').click()
  const status = (value) =>
    until(
      async () =>
        (await app.browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === value,
      `settings ${value}`
    )
  const auto = () => app.browser.$(`button[aria-label="${autoLabel}"]`)
  const choice = (group) => app.browser.$(`button[aria-label="Expand ${group.toLowerCase()}"]`)
  const assertChoice = (group, label) =>
    until(
      async () => (await choice(group).getAttribute('aria-checked')) === String(label === 'Open'),
      `${group} uses ${label}`
    )
  const choose = async (group, label) => {
    await choice(group).click()
    await assertChoice(group, label)
  }
  const preferences = async () => {
    const [snapshot] = await app.browser.execute(async () => [await window.__TAURI_INTERNALS__.invoke('read_settings')])
    return Object.fromEntries(snapshot.settings.map(({ key, value }) => [key, value]))
  }
  const openHistory = async (session, turn) => {
    const row = app.browser.$(`[data-session-row-id="${session}"] [role="button"]`)
    await row.waitForExist({ timeout: 15000 })
    if ((await row.getAttribute('aria-current')) !== 'true') await row.click()
    const completed = app.browser.$(
      `[data-session-id="${session}"][data-turn-id="${turn}"][data-turn-status="completed"]`
    )
    // The folded history wrapper may not count as displayed in WebKit; its bar is the visible control.
    await completed.waitForExist({ timeout: 15000 })
    await completed.$('button[data-slot="turn-line"]').waitForDisplayed({ timeout: 15000 })
  }
  const openTurn = async () => {
    const bar = app.browser.$('[data-slot="turn-line"]')
    await bar.waitForExist()
    if ((await bar.getAttribute('aria-expanded')) === 'false') await bar.click()
    await waitForHistoryContent(app.browser)
  }
  const run = () => app.browser.$('[data-slot="tool-run"] > span > button[aria-expanded]')
  const runIs = (expanded) =>
    until(async () => (await run().getAttribute('aria-expanded')) === String(expanded), `tool run expanded ${expanded}`)
  const outputIsOpen = async () => {
    await runIs(true)
    await app.browser.$('[data-slot="tool-line"] button[aria-expanded="true"]').waitForDisplayed()
    await until(
      async () => (await app.browser.$('[data-slot="tool-line"]').getText()).includes('fixture was read'),
      'saved detail exposes tool output'
    )
  }

  const checkSections = async (page, names) => {
    const labels = { Sessions: 'Behavior', Archive: 'Automatic archive' }
    const sections = app.browser.$(`nav[aria-label="${page} sections"]`)
    for (const name of names) {
      // The native driver focuses the trigger again after .click(). Start
      // with focus on the button and let the app choose the destination.
      const trigger = sections.$(`button=${labels[name] ?? name}`)
      await trigger.waitForDisplayed()
      await app.browser.execute(
        (button) => {
          button.focus()
          button.click()
        },
        await trigger
      )
      await until(
        () =>
          app.browser.execute((title) => {
            const group = document.activeElement
            const viewport = document.querySelector('[data-slot="settings-content"]').getBoundingClientRect()
            const rect = group.getBoundingClientRect()
            return (
              group.matches('section') &&
              group.getAttribute('aria-label') === title &&
              rect.top >= viewport.top - 1 &&
              rect.top < viewport.bottom
            )
          }, name),
        `jump focuses and reveals ${name}`
      )
    }
  }
  await navigate('General')
  await status('saved')
  await capture.general()
  await checkSections('General', ['Editor', 'Diagnostics'])
  await navigate('Appearance')
  await capture.appearance()
  await checkSections('Appearance', ['Text', 'Transparency'])
  await navigate('Archive')
  await until(
    async () => (await app.browser.$('[data-slot="settings-content"]').getText()).includes('No archived sessions.'),
    'the empty archive has loaded'
  )
  await capture.archive()
  await checkSections('Archive', ['Archived sessions', 'Archive'])
  await navigate('Sessions')
  await status('saved')
  assert.equal(await auto().getAttribute('aria-checked'), 'false')
  const keepRunning = app.browser.$('button[aria-label="Keep sessions running when the window closes"]')
  if (process.platform === 'win32') assert.equal(await keepRunning.isExisting(), false)
  else assert.equal(await keepRunning.getAttribute('aria-checked'), 'true')
  await auto().click()
  await status('saved')
  assert.equal(await auto().getAttribute('aria-checked'), 'true')
  assert.equal((await preferences())['general.autoContinue'], true)
  await capture.sessions()
  await checkSections('Sessions', ['Permissions', 'Sessions'])
  await closeSettings()

  await app.setup()
  await app.send('Keep the tool output available in this conversation')
  await app.gate('continue')
  await app.terminal('completed', { expand: false })
  const { session, turn } = await app.identity()
  await openTurn()
  await runIs(false)

  await navigate('Transcript')
  await assertChoice('Tool calls', 'Folded')
  await choose('Tool calls', 'Open')
  await status('saved')
  await choose('Command output', 'Open')
  await status('saved')
  await capture.sessionView()
  await closeSettings()
  await openTurn()
  await outputIsOpen()

  await app.close()
  const originalScenario = app.scenario
  // The first launch supplies saved tool output; the next uses the same store and a peer awaiting approval.
  app.scenario = 'approval-command'
  await app.open()
  await openHistory(session, turn)
  await openTurn()
  await runIs(true)
  await navigate('Sessions')
  await status('saved')
  assert.equal(await auto().getAttribute('aria-checked'), 'true')
  await navigate('General')
  await capture.narrow()
  await closeSettings()

  const waitingPrompt = 'Keep this saved message while its command waits for approval'
  await app.newSession()
  await app.setup()
  await app.send(waitingPrompt)
  await app.approval()
  const { session: waitingSession, turn: waitingTurn } = await app.identity()
  assert.notEqual(waitingSession, session)
  const waiting = () =>
    app.browser.$(`[data-session-id="${waitingSession}"][data-turn-id="${waitingTurn}"][data-turn-status="working"]`)
  const awaiting = () => waiting().$('[data-slot="awaiting-request-row"]')
  const waitingBar = () => waiting().$('[data-slot="turn-line"]')
  await awaiting().waitForDisplayed()
  assert.match(await awaiting().getText(), /Awaiting approval/)
  assert.match(await waitingBar().getText(), /^Working for /)
  await app.capture('settings-before-write-fault')

  await navigate('Transcript')
  await assertChoice('Tool calls', 'Open')
  await assertChoice('Command output', 'Open')

  // This is the case's private store. SQLite fails the transaction before the setting or receipt commits.
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
  try {
    const stored = db.prepare("SELECT value FROM settings WHERE key = 'sessionView'")
    const committed = stored.get().value
    db.exec(`CREATE TRIGGER reject_session_view BEFORE UPDATE ON settings
      WHEN NEW.key = 'sessionView' BEGIN SELECT RAISE(ABORT, 'Settings write test failure'); END;`)
    await choose('Tool calls', 'Folded')
    await status('error')
    assert.match(
      await app.browser.$('[data-slot="settings-save-status"]').getText(),
      /[.!?] Your last saved settings are still in use\./
    )
    assert.equal((await preferences()).sessionView.toolCalls, 'open')
    assert.equal(stored.get().value, committed)
    assert.equal(
      await app.browser.execute(
        () =>
          !document
            .querySelector('[data-slot="settings-content"]')
            .contains(document.querySelector('[data-slot="settings-save-status"]'))
      ),
      true,
      'save failure remains outside the scrolling page'
    )
    await capture.failed()
    db.exec('DROP TRIGGER reject_session_view')
    // A SQLite write fault latches until the engine reopens; Retry must report that it still cannot save.
    await app.browser.$('button=Retry save').click()
    await status('error')
    await assertChoice('Tool calls', 'Folded')
    assert.equal((await preferences()).sessionView.toolCalls, 'open')
    assert.equal(stored.get().value, committed)
  } finally {
    db.close()
  }
  await closeSettings()
  const storageError = app.browser.$('[data-slot="storage-error"]')
  await storageError.waitForDisplayed()
  assert.match(
    await storageError.getText(),
    /Saving stopped.*Saved history can still be read\. Restart ByteBite Code to save new work\..*History write failed: Settings write test failure/s
  )
  const message = app.browser.$('textarea[aria-label="Message"]')
  assert.equal(await message.getProperty('readOnly'), true)
  assert.equal(await message.getAttribute('placeholder'), 'Saving stopped. Restart ByteBite Code to send')
  await until(
    async () =>
      (await waitingBar().getText()) === 'Working' &&
      !(await awaiting().isExisting()) &&
      !(await app.browser.$('[aria-label="Approval request"]').isExisting()),
    'unsaved runtime end shows only the saved Turn status'
  )
  assert.equal(await waitingBar().$('.text-breathe').isExisting(), false)
  assert.equal(await waiting().$('[data-slot="turn-activity-line"]').isExisting(), false)
  assert.ok((await waiting().getText()).includes(waitingPrompt))
  await app.capture('settings-storage-fault')

  // Committed history stays readable while the write fault latches. Leaving the Session
  // and selecting it again reads its history afresh, without a relaunch, and renders
  // the last committed detail choice.
  await app.newSession()
  await openHistory(session, turn)
  await openTurn()
  await outputIsOpen()
  // Query again: navigation rendered a new banner element.
  await app.browser.$('[data-slot="storage-error"]').waitForDisplayed()

  // The write fault latches until the engine reopens; relaunch before making another edit.
  await app.close()
  app.scenario = originalScenario
  await app.open()
  await openHistory(session, turn)
  await openTurn()
  assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
  await outputIsOpen()
  await navigate('Transcript')
  await status('saved')
  await assertChoice('Tool calls', 'Open')
  await assertChoice('Command output', 'Open')
  await choose('Tool calls', 'Folded')
  await status('saved')
  assert.equal((await preferences()).sessionView.toolCalls, 'folded')
  await closeSettings()
  await openHistory(session, turn)
  await openTurn()
  await runIs(false)
  app.result.assertions.push(
    'Sessions and Transcript autosave through the real engine and survive Quit and relaunch. A SQLite write fault leaves the draft and performs no settings write on save or Retry. The waiting Turn keeps its saved message and status while its approval, live activity, and elapsed timer disappear. The original Turn reopens with the last committed detail choice before relaunch. After relaunch a new save changes the rendered Turn.'
  )
}
