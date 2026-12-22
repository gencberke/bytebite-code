import assert from 'node:assert/strict'
import { appendFile, readFile, rename, rm, symlink, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { overSettings } from './provider-profiles.mjs'

/** The real Settings viewer reads only the host's own filtered diagnostic snapshot. */
export async function localErrorLog(app, capture, settle) {
  const { browser } = app
  const view = () => browser.$(overSettings)
  const contents = () => browser.$('[aria-label="Error log contents"]')
  const trigger = () => browser.$('button=Open log')
  const groups = () => browser.$('aside[aria-label="Settings pages"]')
  const open = async () => {
    await trigger().click()
    await view().waitForExist()
    await settle(browser)
    await view().waitForDisplayed()
    assert.match(await view().getText(), /Local error log/)
  }
  const close = async () => {
    await browser.keys('Escape')
    await settle(browser)
    await view().waitForExist({ reverse: true })
    await until(
      () => browser.execute(() => document.activeElement?.textContent?.trim() === 'Open log'),
      'log close restores the Open log control'
    )
  }
  const file = join(app.dataDir, 'diagnostics', 'errors.jsonl')

  await app.setup()
  await browser.$('button[aria-label="Settings"]').click()
  await groups().$('button=General').click()
  await open()
  await contents().waitForDisplayed()
  assert.equal(await contents().getText(), 'No errors recorded.')
  assert.match(await view().getText(), /diagnostics[\\/]errors\.jsonl/)
  await capture('local-log-empty')
  await close()

  // Let the real provider check fail. Its typed category is recorded by the engine.
  await app.gate('handshake-failure')
  await groups().$('button=Providers').click()
  await browser.$('section[aria-label="Providers"] header').$('button=Check all').click()
  const defaultProvider = browser.$('[data-provider-instance="default"]')
  await until(
    async () => (await defaultProvider.getAttribute('data-provider-status')) === 'failed',
    'scripted provider check fails through the real host'
  )
  await until(
    () =>
      browser.execute(async () => {
        const snapshot = await window.__TAURI_INTERNALS__.invoke('read_local_error_log')
        return snapshot.content.includes('[provider.check]')
      }),
    'provider check is available in the filtered log'
  )
  await groups().$('button=General').click()
  await open()
  await contents().waitForDisplayed()
  assert.match(await contents().getText(), /\[provider\.check\] Codex check failed/)
  assert.doesNotMatch(await contents().getText(), /scripted handshake failed/)
  await close()

  // An invalid on-disk record is skipped, and the valid entry remains readable.
  const rawRecord = 'private malformed log fixture'
  await appendFile(file, `\n{${rawRecord}}\n`)
  const original = await readFile(file)
  await open()
  await contents().waitForDisplayed()
  assert.match(await view().getText(), /Some stored entries could not be read/)
  assert.match(await contents().getText(), /\[provider\.check\]/)
  assert.doesNotMatch(await view().getText(), /private malformed log fixture/)
  await capture('local-log-warning')
  await close()

  // Redirect only the disposable active file to provoke a real host read error.
  const saved = `${file}.acceptance`
  const unrelated = join(process.platform === 'win32' ? app.workspace : app.dataDir, 'unrelated.txt')
  await writeFile(unrelated, 'private unrelated fixture', { mode: 0o600 })
  await rename(file, saved)
  try {
    // Windows can create directory junctions without symlink privileges.
    if (process.platform === 'win32') await symlink(app.workspace, file, 'junction')
    else await symlink(unrelated, file)
    await open()
    const retry = browser.$('button=Retry reading log')
    await retry.waitForDisplayed()
    assert.match(await view().getText(), /local error log file could not be read/)
    assert.doesNotMatch(await view().getText(), /private unrelated fixture/)
    await capture('local-log-failed')
  } finally {
    await rm(file, { force: true })
    await rename(saved, file)
  }
  await browser.$('button=Retry reading log').click()
  await contents().waitForDisplayed()
  assert.match(await contents().getText(), /\[provider\.check\]/)
  assert.match(await view().getText(), /Some stored entries could not be read/)
  assert.deepEqual(await readFile(file), original)
  await close()

  const folder = join(app.dataDir, 'diagnostics', 'provider')
  const openFolder = () => browser.$('button=Open folder')
  await openFolder().scrollIntoView({ block: 'center' })
  await capture('provider-logs')
  const held = `${folder}.acceptance`
  await rename(folder, held)
  try {
    await symlink(app.workspace, folder, process.platform === 'win32' ? 'junction' : 'dir')
    await browser.execute((button) => button.focus(), await openFolder())
    await openFolder().click()
    const retryFolder = browser.$('button[aria-label="Try again to open provider communication logs"]')
    await retryFolder.waitForDisplayed()
    assert.ok(await browser.execute((button) => document.activeElement === button, await retryFolder))
    assert.equal(
      await browser.$('span[role="alert"]').getText(),
      'Could not open the folder. Check access and try again.'
    )
    await assert.rejects(readFile(join(app.workspace, 'events.jsonl')), { code: 'ENOENT' })
    await capture('provider-logs-failed')
  } finally {
    await rm(folder, { force: true })
    await rename(held, folder)
  }
  await browser.$('button=Try again').click()
  await until(
    async () => (await openFolder().isExisting()) && (await openFolder().getAttribute('aria-busy')) === 'false',
    'the system file manager accepted the repaired provider log folder'
  )
  assert.equal(await browser.$('button=Try again').isExisting(), false)
  app.result.assertions.push(
    'General opened the empty local log. A failed real provider check supplied a typed entry. The host skipped malformed data, refused a redirected file, and recovered on Retry after repair with no log writes from the viewer.',
    'The provider log action refused a redirected folder and opened the verified directory after repair.'
  )
}
