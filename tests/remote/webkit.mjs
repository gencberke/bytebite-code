// Run only through acceptance.mjs, against its ephemeral loopback directory.
import assert from 'node:assert/strict'
import { randomBytes } from 'node:crypto'
import { remote } from 'webdriverio'

const { BYTEBITE_REMOTE_TEST_ORIGIN: origin, WEBKIT_BIN: binary, WEBKIT_PORT } = process.env
const timeout = 30000

async function smoke() {
  assert.match(origin, /^http:\/\/127\.0\.0\.1:[1-9]\d{0,4}$/)
  const username = 'webkit-' + randomBytes(8).toString('hex')
  const password = randomBytes(24).toString('hex')
  const registration = await globalThis.fetch(origin + '/api/v1', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    redirect: 'error',
    body: JSON.stringify({ kind: 'register', username, password }),
    signal: globalThis.AbortSignal.timeout(timeout)
  })
  assert.ok(registration.ok && (await registration.json()).kind === 'account')
  const browser = await remote({
    logLevel: 'silent',
    connectionRetryCount: 0,
    connectionRetryTimeout: timeout,
    hostname: '127.0.0.1',
    port: Number(WEBKIT_PORT),
    path: '/',
    capabilities: {
      browserName: 'MiniBrowser',
      'wdio:enforceWebDriverClassic': true,
      'webkitgtk:browserOptions': { args: ['--automation'], binary }
    }
  })
  try {
    await browser.setWindowSize(390, 900)
    await browser.url(origin)
    const user = browser.$('input[name="username"]')
    await user.waitForDisplayed({ timeout })
    assert.equal(new URL(await browser.getUrl()).origin, origin)
    await user.setValue(username)
    await browser.$('input[name="password"]').setValue(password)
    await browser.$('input[name="label"]').setValue('WebKit phone')
    await browser.$('form button[type="submit"]').click()
    await browser.$('h2=No computers yet').waitForDisplayed({ timeout })
    // WebKit can acknowledge refresh before replacing the previous document.
    await browser.execute(() => {
      globalThis.__previousDocument = true
    })
    await browser.refresh()
    await browser.waitUntil(() => browser.execute(() => !globalThis.__previousDocument), { timeout })
    await browser.$('h2=No computers yet').waitForDisplayed({ timeout })
  } finally {
    await browser.deleteSession()
  }
}

try {
  await smoke()
} catch {
  // WebDriver errors can contain form values, including the one-use password.
  process.exitCode = 1
}
