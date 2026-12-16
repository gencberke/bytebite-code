// Native Session notifications (GEN-41). Acceptance builds record what the host would deliver in
// `notifications.json` in the control directory, instead of calling macOS's notification center.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/** The recorded permission, requests, every delivery, what is shown now and the Dock badge. */
export async function notificationRecord(app) {
  return JSON.parse(await readFile(join(app.control, 'notifications.json'), 'utf8'))
}

/** Turns Notifications on in Settings, as a person does, and waits for the saved value. */
export async function turnOnNotifications(app) {
  const master = () => app.browser.$('button[aria-label="Notifications"]')
  const saved = async () => {
    const [snapshot] = await app.browser.execute(async () => [await window.__TAURI_INTERNALS__.invoke('read_settings')])
    return snapshot.settings.find(({ key }) => key === 'notifications')?.value
  }
  await app.browser.$('button[aria-label="Settings"]').click()
  await app.browser.$('aside[aria-label="Settings pages"]').$('button=Notifications').click()
  await app.browser.$('h1=Notifications').waitForDisplayed()
  assert.equal(await master().getAttribute('aria-checked'), 'false', 'off until turned on')
  await master().click()
  await until(async () => (await saved())?.enabled === true, 'Notifications are saved on')
  await until(async () => (await master().getAttribute('aria-checked')) === 'true', 'the switch shows on')
  const record = await notificationRecord(app)
  assert.equal(record.permission, 'authorized')
  assert.equal(record.requests, 1, 'the recording sink receives one permission request')
  await app.capture('notifications-on')
  await app.browser.$('button[aria-label="Close settings"]').click()
  await app.browser.$('[data-slot="settings-page"]').waitForExist({ reverse: true })
}
