import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, until } from './codex-app.mjs'

function savedState(app) {
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
  try {
    return Object.fromEntries(
      ['metadata', 'sessions', 'turns', 'items', 'requests', 'projects', 'receipts', 'owned_runtimes'].map((table) => [
        table,
        db.prepare(`SELECT * FROM ${table} ORDER BY rowid`).all()
      ])
    )
  } finally {
    db.close()
  }
}

async function tools(browser, open) {
  const toggle = browser.$('aside[aria-label="Mock development"] > button')
  if ((await toggle.getAttribute('aria-expanded')) !== String(open)) await toggle.click()
}
async function advance(browser) {
  await tools(browser, true)
  await browser.$('button=Advance 2s').click()
  await tools(browser, false)
}
async function capture(app, name) {
  await tools(app.browser, false)
  for (const theme of ['light', 'dark']) {
    await app.browser.execute((theme) => {
      document.documentElement.classList.toggle('dark', theme === 'dark')
      document.documentElement.dataset.motion = 'reduced'
    }, theme)
    await app.browser.executeAsync((done) => {
      document.body.getBoundingClientRect()
      Promise.all(
        document
          .getAnimations()
          .filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
          .map((animation) => animation.finished.catch(() => {}))
      ).then(() => requestAnimationFrame(() => requestAnimationFrame(done)))
    })
    await app.capture(`${name}-${theme}`)
  }
  await app.browser.execute(() => document.documentElement.classList.remove('dark'))
}

export async function runMockJourneys({ service, binary, run }) {
  await mkdir(run, { recursive: true })
  const app = new CodexApp(service, binary, run, 'pilot', 'ordinary')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    try {
      await browser.url(
        new URL('/mock.html?scenario=pilot&stage=launch&profile=ready&autoplay=0&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.$('aside[aria-label="Mock development"]').waitForDisplayed()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      await capture(app, 'launch')
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.send('Review the sample workspace')
      const active = (await app.identity()).session
      await capture(app, 'working')
      await app.selectSession(saved)
      await browser.$('textarea[aria-label="Message"]').setValue('Draft preserved during background work')
      await advance(browser)
      assert.equal(
        await browser.$(`[data-session-row-id="${active}"]`).getAttribute('data-session-state'),
        'needs-approval'
      )
      await app.selectSession(active)
      await browser.$('button=Run once').waitForDisplayed()
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), '')
      await capture(app, 'approval')
      await browser.$('button=Run once').click()
      await browser.$('[data-response-submitted="true"]').waitForExist()
      await capture(app, 'answer-submitting')
      await advance(browser)
      await app.terminal('completed')
      assert.match(await app.text(), /README/)
      await capture(app, 'settled')
      await app.selectSession(saved)
      assert.equal(
        await browser.$('textarea[aria-label="Message"]').getValue(),
        'Draft preserved during background work'
      )
      await app.selectSession(active)
      await app.send('Continue reviewing')
      await until(async () => (await browser.$$('[data-turn-status]')).length === 2, 'follow-up admission')
      await browser.$('button[aria-label="Stop the agent"]').waitForDisplayed()
      await browser.$('button[aria-label="Stop the agent"]').click()
      await until(
        async () =>
          (await browser.$$('[data-turn-status]'))
            .at(-1)
            .getAttribute('data-turn-status')
            .then((s) => s === 'stopping'),
        'follow-up stopping'
      )
      await capture(app, 'stopping')
      await advance(browser)
      assert.equal(
        await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status'),
        'interrupted'
      )
      await capture(app, 'interrupted')
      const menu = browser.$(`[data-session-row-id="${active}"] button[aria-label^="Session actions:"]`)
      await menu.click()
      await browser.keys('ArrowDown')
      await browser.keys('Home')
      await browser.keys('Enter')
      const title = browser.$('input[aria-label="Session title"]')
      await title.waitForDisplayed()
      await title.setValue('Mock pilot review')
      await browser.keys('Enter')
      await until(
        async () => (await browser.$(`[data-session-row-id="${active}"]`).getText()).includes('Mock pilot review'),
        'renamed Session'
      )
      await browser.$(`[data-session-row-id="${active}"] button[aria-label^="Session actions:"]`).click()
      await browser.keys('ArrowDown')
      await browser.$('[role="menuitem"]=Pin').click()
      await browser.$('[aria-label="Pinned"]').waitForExist()
      await capture(app, 'renamed-pinned')
      assert.deepEqual(savedState(app), before, 'mock interactions must not mutate the native engine store')
      assert.deepEqual(await app.records(), [], 'mock interactions must not start or contact a provider')
      app.result.assertions.push(
        'Shared-screen pilot: first/follow-up, work, approval/submission/receipt, background navigation, per-Session draft, Stop, rename and pin; native store unchanged, zero provider traffic'
      )
    } catch (error) {
      await app.capture('mock-failure')
      await writeFile(join(app.output, 'mock-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      // Host teardown returns to the real entry; mock Quit is itself simulated.
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  await writeFile(join(run, 'results.json'), JSON.stringify([app.result], null, 2))
}
