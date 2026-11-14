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
async function advance(browser, duration = '2s') {
  await tools(browser, true)
  await browser.$(`button=Advance ${duration}`).click()
  await tools(browser, false)
}
async function capture(app, name) {
  if (await app.browser.$('aside[aria-label="Mock development"]').isExisting()) await tools(app.browser, false)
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

async function runMockPilot({ service, binary, run }) {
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
  return app.result
}

async function runConversation({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'conversation', 'ordinary')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    try {
      await browser.url(new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&motion=reduced', origin).href)
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.send('Plan the update, confirm scope and verify the result')
      const active = (await app.identity()).session
      await browser.$('[data-slot="plan-card"]').waitForExist()
      await browser.$('[data-slot="docked-task-list"]').waitForExist()
      await capture(app, 'work-plan')
      await advance(browser)
      await browser.$('button=Run once').click()
      await advance(browser)
      const card = browser.$('[data-question-request]')
      await card.waitForDisplayed()
      assert.equal(
        await browser.$(`[data-session-row-id="${active}"]`).getAttribute('data-session-state'),
        'needs-answer'
      )
      assert.equal(await browser.$('button=Next').isEnabled(), false, 'required question needs an answer')
      await capture(app, 'question-required')
      await card.$('[role="radio"]*=Blue').click()
      await card.$('[role="checkbox"]*=Sidebar').waitForDisplayed()
      await card.$('[role="checkbox"]*=Sidebar').click()
      await card.$('[role="checkbox"]*=Composer').click()
      await app.selectSession(saved)
      await app.selectSession(active)
      assert.equal(await card.$('[role="checkbox"]*=Sidebar').getAttribute('aria-checked'), 'true')
      assert.equal(await card.$('[role="checkbox"]*=Composer').getAttribute('aria-checked'), 'true')
      await card.$('button=Color').click()
      await card.$('input[aria-label="Your answer"]').setValue('Slate')
      await card.$('button=Next').click()
      await capture(app, 'question-draft-restored')
      await card.$('button=Submit').click()
      await browser.$('[data-question-request][data-response-submitted="true"]').waitForExist()
      await capture(app, 'question-submitting')
      await advance(browser, '500ms')
      await browser.$('[data-slot="turn-activity-line"]*=Finalizing changes').waitForDisplayed()
      assert.equal(await app.state(), 'working')
      await capture(app, 'finalizing')
      await browser.execute(() => {
        document.documentElement.dataset.motion = 'full'
      })
      await app.capture('finalizing-full-motion')
      await advance(browser)
      await app.terminal('completed')
      assert.match(await browser.$('[data-question-receipt]').getText(), /Slate/)
      assert.match(await browser.$('[data-question-receipt]').getText(), /Sidebar, Composer/)
      await browser.$('[data-slot="task-list"][aria-label="Tasks 3/3"]').waitForExist()
      assert.match(await browser.$('[data-slot="conversation-artifacts"]').getText(), /3,040 tokens reported/)
      await browser.$('button[aria-label="Context 2% used"]').click()
      await browser.$('[data-slot="popover-content"]').waitForDisplayed()
      assert.match(await browser.$('[data-slot="popover-content"]').getText(), /3,040 of 128,000/)
      await capture(app, 'reported-context')
      await browser.keys('Escape')
      await capture(app, 'settled-plan-tasks-usage')

      await tools(browser, true)
      await browser.$('button=Failed work').click()
      await browser.$('button=Run once').waitForDisplayed()
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      await app.terminal('failed')
      assert.match(await browser.$('[data-question-receipt]').getText(), /Cancelled/)
      assert.match(await browser.$('[data-slot="conversation-artifacts"]').getText(), /Usage not reported/)
      await capture(app, 'cancelled-and-failed')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      for (const [file, state] of [
        ['session-requests/question-card', 'twoQuestionsOnSecond'],
        ['session-requests/question-card', 'sending'],
        ['session-timeline/conversation-artifacts', 'finalizing'],
        ['session-timeline/conversation-artifacts', 'usageUnavailable']
      ]) {
        await browser.url(
          new URL(`/fixtures.html?file=components/${file}&state=${state}&bare=1&motion=reduced`, origin).href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      app.result.assertions.push(
        'J03/J05: plan/task progress, failed tool with successful Turn, required/single/multiple/free-text answers, drafts across navigation, submitting/finalizing, receipt/usage, explicit cancellation and failed outcome; isolated mock effects'
      )
    } catch (error) {
      await app.capture('mock-failure')
      await writeFile(join(app.output, 'mock-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

export async function runMockJourneys({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const cases = { pilot: runMockPilot, conversation: runConversation }
  assert.ok(!only || cases[only], `Unknown mock journey: ${only}`)
  const results = []
  for (const [name, execute] of Object.entries(cases)) {
    if (only && only !== name) continue
    results.push(await execute({ service, binary, run }))
    await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
  }
}
