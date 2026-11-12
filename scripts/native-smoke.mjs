import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { startWdioSession, cleanupWdioSession, createTauriCapabilities } from '@wdio/tauri-service'
const output = resolve('artifacts/native-smoke')
await mkdir(output, { recursive: true })
let browser
try {
  browser = await startWdioSession(
    createTauriCapabilities(resolve('target/debug/sphyrna-desktop'), {
      driverProvider: 'embedded',
      logLevel: 'warn',
      startTimeout: 30000
    }),
    { captureBackendLogs: true, logDir: output }
  )
  const origin = await browser.getUrl()
  assert.match(origin, /tauri\.localhost|tauri:\/\//)
  await browser.url(new URL('/fixtures.html?file=components/composer/composer&theme=light&motion=reduced', origin).href)
  const message = await browser.$('textarea[aria-label="Message"]')
  await message.waitForDisplayed({ timeout: 15000 })
  await message.setValue('Native WebKit smoke')
  assert.equal(await message.getValue(), 'Native WebKit smoke')
  await browser.saveScreenshot(resolve(output, 'webview.png'))
  await writeFile(
    resolve(output, 'result.json'),
    JSON.stringify(
      {
        passed: true,
        origin,
        capabilities: browser.capabilities,
        action: 'Typed into the fixture composer in the actual Tauri WKWebView; tooling smoke only, not A1.'
      },
      null,
      2
    )
  )
} finally {
  if (browser) await cleanupWdioSession(browser)
}
