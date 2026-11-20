import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, showChanges, until } from './codex-app.mjs'

function savedState(app) {
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
  try {
    const tables = db
      .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT GLOB 'sqlite_*' ORDER BY name")
      .all()
    return Object.fromEntries(
      tables.map(({ name }) => {
        const identifier = '"' + name.replaceAll('"', '""') + '"'
        return [name, db.prepare(`SELECT * FROM ${identifier}`).all()]
      })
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
  if (await browser.$('[role=\"dialog\"]').isExisting()) {
    await browser.keys(duration === '500ms' ? ['Alt', 'Shift', 'ArrowRight'] : ['Alt', 'ArrowRight'])
    return
  }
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
    await app.browser.executeAsync(async (done) => {
      // Descendant transitions can begin after an inherited theme color changes.
      for (let round = 0; round < 8; round++) {
        document.body.getBoundingClientRect()
        const animations = document
          .getAnimations()
          .filter(
            (animation) =>
              animation.effect?.getTiming().iterations !== Infinity &&
              (animation.playState === 'running' || animation.pending)
          )
        await Promise.all(animations.map((animation) => animation.finished.catch(() => {})))
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
        if (
          !document
            .getAnimations()
            .some(
              (animation) =>
                animation.effect?.getTiming().iterations !== Infinity &&
                (animation.playState === 'running' || animation.pending)
            )
        )
          break
      }
      done()
    })
    await app.capture(`${name}-${theme}`)
  }
  await app.browser.execute(() => document.documentElement.classList.remove('dark'))
}

async function runMockPilot({ service, binary, run }) {
  await mkdir(run, { recursive: true })
  const app = new CodexApp(service, binary, run, 'pilot', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    try {
      await browser.url(
        new URL('/mock.html?scenario=pilot&stage=launch&profile=ready&autoplay=0&checks=ready&motion=reduced', origin)
          .href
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
  const app = new CodexApp(service, binary, run, 'conversation', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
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
      // Depth: an accepted answer is not a confirmed delivery if Stop or restart wins.
      for (const outcome of ['stop', 'restart']) {
        await browser.url(
          new URL('/mock.html?scenario=m1&stage=question&autoplay=0&checks=ready&motion=reduced', origin).href
        )
        await browser.$('[data-question-request]').waitForDisplayed()
        await browser.$('[data-question-request]').$('[role="radio"]*=Blue').click()
        await browser.$('[data-question-request]').$('[role="checkbox"]*=Sidebar').waitForDisplayed()
        await browser.$('[data-question-request]').$('[role="checkbox"]*=Sidebar').click()
        await browser.$('[data-question-request]').$('button=Submit').click()
        await browser.$('[data-question-request][data-response-submitted="true"]').waitForExist()
        if (outcome === 'stop') await browser.$('button[aria-label="Stop the agent"]').click()
        else {
          await tools(browser, true)
          await browser.$('button=Restart app').click()
          await tools(browser, false)
        }
        await advance(browser)
        await app.terminal('interrupted')
        const receipt = await browser.$('[data-question-receipt]').getText()
        assert.match(receipt, /Blue/)
        assert.match(receipt, /Sidebar/)
        assert.match(receipt, /The answer may not have reached the provider/)
        assert.match(receipt, outcome === 'stop' ? /Cancelled/ : /No longer answerable/)
        assert.doesNotMatch(receipt, /Resolved/)
        assert.equal(await browser.$('[data-question-request]').isExisting(), false)
        await browser.$('[data-question-receipt]').scrollIntoView({ block: 'center' })
        await capture(app, `question-${outcome}-uncertain`)
      }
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
        'J03/J05: plan/task progress, failed tool with successful Turn, required/single/multiple/free-text answers, drafts across navigation, submitting/finalizing, receipt/usage, explicit cancellation and failed outcome; accepted answers remain inspectable and uncertain after Stop or restart; isolated mock effects'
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

// The WebKit driver's option.click() does not perform the native select default action.
// Drive the actual DOM control's change event; this is not physical-input evidence.
async function chooseSelect(browser, label, value) {
  await browser.execute(
    (label, value) => {
      const select = [...document.querySelectorAll('select')].find(
        (element) => element.getAttribute('aria-label') === label
      )
      if (!select || ![...select.options].some((option) => option.value === value))
        throw new Error('Select option missing')
      select.value = value
      select.dispatchEvent(new Event('change', { bubbles: true }))
    },
    label,
    value
  )
}

async function runProjects({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'projects', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const menu = async (id, label) => {
      await browser.$(`[data-session-row-id="${id}"] button[aria-label^="Session actions:"]`).click()
      await browser.keys('ArrowDown')
      if (label === 'Rename') {
        await browser.keys('Home')
        await browser.keys('Enter')
      } else await browser.$(`[role="menuitem"]=${label}`).click()
    }
    const scenario = async (value) => {
      await tools(browser, true)
      await chooseSelect(browser, 'Workspace scenario', value)
      await tools(browser, false)
    }
    const stop = async () => {
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
    }
    const newSession = async (text) => {
      await app.newSession()
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await advance(browser, '500ms')
      await app.send(text)
      return (await app.identity()).session
    }
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      assert.match(await browser.$('button[aria-label="Project"]').getText(), /Without a project/)
      await capture(app, 'managed-launch')
      await app.send('Create a clear project summary and keep the important details')
      const first = (await app.identity()).session
      await browser.$('[data-slot="workspace-session"]').waitForExist()
      const source = (await browser.$('[data-slot="workspace-session"]').getText()).split('\n')[0]
      assert.match(source, /\/mock\/workspaces\/mock-/)
      await menu(first, 'Delete…')
      await browser.$('[role="dialog"]').$('button=Delete').click()
      await until(async () => (await browser.$('body').getText()).includes('Stop active work'), 'busy deletion refusal')
      await capture(app, 'busy-delete-refused')
      await menu(first, 'Rename')
      await browser.$('input[aria-label="Session title"]').waitForDisplayed()
      await browser.$('input[aria-label="Session title"]').setValue('My project notes')
      await browser.keys('Enter')
      await stop()
      await advance(browser)
      assert.match(await browser.$(`[data-session-row-id="${first}"]`).getText(), /My project notes/)
      await menu(first, 'Pin')
      await browser.$('[aria-label="Pinned"]').waitForExist()
      await menu(first, 'Move to project…')
      await browser.$('button=Preview move').click()
      await browser.$('[data-slot="project-adoption"][data-phase="preview"]').waitForExist()
      assert.equal(await browser.$('button=Move session').isEnabled(), false)
      await capture(app, 'existing-project-conflict')
      await browser.$('button=Keep project file').click()
      await browser.$('button=Move session').click()
      await browser.$('[data-phase="moving"]').waitForExist()
      await capture(app, 'moving')
      await advance(browser)
      await browser.$('[data-phase="moved"]').waitForExist()
      await capture(app, 'moved')
      await browser.$('button=Done').click()
      assert.equal((await app.identity()).session, first)
      assert.match(await browser.$('[data-slot="workspace-session"]').getText(), /\/mock\/ledger-api/)
      await app.send('Continue the same conversation after moving')
      await until(async () => (await browser.$$('[data-turn-status]')).length === 2, 'continuation after move')
      await stop()
      await menu(first, 'Unpin')
      await capture(app, 'adopted-session')
      const second = await newSession('Prepare the next standalone workspace')
      const secondPath = (await browser.$('[data-slot="workspace-session"]').getText()).split('\n')[0]
      assert.notEqual(secondPath, source, 'each managed Session needs its own workspace')
      await stop()
      await scenario('move-failure')
      await menu(second, 'Move to project…')
      await chooseSelect(browser, 'Destination project', 'new')
      await browser.$('input[aria-label="New project name"]').waitForDisplayed()
      await browser.$('input[aria-label="New project name"]').setValue('Design notes')
      await browser.$('button=Preview move').click()
      await browser.$('button=Move session').click()
      await advance(browser)
      await browser.$('[data-phase="failed"]').waitForExist()
      await capture(app, 'move-failed')
      assert.match(await browser.$('[data-phase="failed"]').getText(), /no files or Session details changed/)
      await browser.$('[role="dialog"]').$('button=Cancel').click()
      await scenario('ready')
      await menu(second, 'Move to project…')
      await chooseSelect(browser, 'Destination project', 'new')
      await browser.$('input[aria-label="New project name"]').waitForDisplayed()
      await browser.$('input[aria-label="New project name"]').setValue('Design notes')
      await browser.$('button=Preview move').click()
      await browser.$('button=Move session').click()
      await advance(browser)
      await browser.$('[data-phase="moved"]').waitForExist()
      await browser.$('button=Done').click()
      assert.equal((await app.identity()).session, second)
      await browser.$('button[aria-label="Project actions: Design notes"]').waitForExist()
      await browser.$('button[aria-label="Project actions: Design notes"]').click()
      await browser.keys('ArrowDown')
      await browser.keys('Home')
      await browser.keys('Enter')
      await browser.$('input[aria-label="Project title"]').waitForDisplayed()
      await browser.$('input[aria-label="Project title"]').setValue('Design journal')
      await browser.keys('Enter')
      await capture(app, 'new-project')
      await scenario('missing-folder')
      await until(
        async () =>
          (await browser.$('textarea[aria-label="Message"]').getAttribute('placeholder')).includes(
            'Workspace folder is missing'
          ),
        'missing folder refusal'
      )
      assert.ok((await browser.$$('[data-turn-status]')).length, 'history remains visible')
      await capture(app, 'missing-folder')
      await scenario('ready')
      await browser.$('button[aria-label="Project actions: Design journal"]').click()
      await browser.keys('ArrowDown')
      await browser.$('[role="menuitem"]=Move up').click()
      await browser.$('button[aria-label="Project actions: Design journal"]').click()
      await browser.keys('ArrowDown')
      await browser.$('[role="menuitem"]=Remove…').click()
      await browser.$('[role="dialog"]').$('button=Remove').click()
      await until(
        async () => !(await browser.$('button[aria-label="Project actions: Design journal"]').isExisting()),
        'project removed'
      )
      assert.equal((await app.identity()).session, second)
      await scenario('continuation-unsupported')
      await menu(second, 'Move to project…')
      await browser.$('button=Preview move').click()
      assert.equal(await browser.$('button=Move session').isEnabled(), false)
      await capture(app, 'move-unsupported')
      await browser.$('[role="dialog"]').$('button=Cancel').click()
      await scenario('title-unavailable')
      const third = await newSession('Keep this first message when the global title model is unavailable')
      await stop()
      await advance(browser)
      await capture(app, 'title-fallback')
      assert.match(await browser.$('[data-slot="workspace-session"]').getText(), /Title model unavailable/)
      await menu(third, 'Delete…')
      await browser.$('[role="dialog"]').$('button=Delete').click()
      await until(async () => !(await browser.$(`[data-session-row-id="${third}"]`).isExisting()), 'session deleted')
      assert.deepEqual(savedState(app), before, 'mock workspace actions leave native store unchanged')
      assert.deepEqual(await app.records(), [], 'mock workspace actions never contact provider')
      for (const state of ['conflicts', 'moving', 'unsupported']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/session-list/project-adoption&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      for (const state of ['generating', 'unavailable']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/session-list/workspace-session&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-title-${state}`)
      }
      app.result.assertions.push(
        'J02: unique managed workspaces, title/manual-rename fencing, busy deletion, pin, existing-root merge/conflict choice, same conversation continuation, new Project, failed move/retry, missing folder readable history, Project order/remove, unsupported continuation, title fallback and delete; zero real effects'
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

async function runWorkControl({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'controls', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const queue = () => browser.$('[data-slot="queued-messages"]')
    const queueText = async (text) => {
      const draft = browser.$('textarea[aria-label="Message"]')
      await draft.setValue(text)
      await draft.click()
      await browser.keys('Enter')
    }
    const profile = async (value) => {
      await tools(browser, true)
      await chooseSelect(browser, 'Work controls scenario', value)
      await tools(browser, false)
    }
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.send('Implement the workspace update')
      const active = (await app.identity()).session
      await queueText('Verify the update with captured defaults')
      await browser.$('button[aria-label="Permissions: Workspace write"]').click()
      await browser.keys('ArrowDown')
      await browser.$('[role="menuitemradio"]*=Read only').click()
      await browser.$('button=Plan').click()
      await capture(app, 'future-modes')
      await browser.$('button[aria-label="Model and options, Codex"]').click()
      await browser.$('[role="option"]*=GPT-6 Luna').click()
      await browser.$('[role="slider"][aria-label="Effort"]').waitForDisplayed()
      await browser.keys('End')
      assert.equal(await browser.$('[role="slider"][aria-label="Effort"]').getAttribute('aria-valuetext'), 'High')
      await browser.keys('Escape')
      await queueText('Plan a read-only follow-up')
      await queueText('Delete this queued message')
      await (await queue().$$('button[aria-label="Delete queued message"]')).at(-1).click()
      assert.equal((await queue().$$('li')).length, 2)
      assert.match(await (await queue().$$('li'))[0].getText(), /Workspace write/)
      assert.match(await (await queue().$$('li'))[1].getText(), /high · Read only · Plan/)
      assert.ok(await browser.$('button[aria-label="Permissions: Read only"]').isExisting())
      await capture(app, 'captured-options')
      await app.selectSession(saved)
      await browser.$('textarea[aria-label="Message"]').setValue('A separate saved draft')
      await app.selectSession(active)
      assert.equal((await queue().$$('li')).length, 2)
      await profile('steer-uncertain')
      await (await queue().$$('button=Steer'))[0].click()
      await advance(browser, '500ms')
      await browser.$('[data-steer-status="uncertain"]').waitForDisplayed()
      assert.equal(await browser.$('button=Resume').isEnabled(), false)
      assert.equal((await queue().$$('li')).length, 2)
      await capture(app, 'steer-uncertain-paused')
      await advance(browser)
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      await app.terminal('completed')
      assert.equal((await browser.$$('[data-turn-status]')).length, 1)
      await capture(app, 'completion-retains-uncertain-queue')
      await browser.$('button=Resume').click()
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      assert.equal((await queue().$$('li')).length, 1)
      assert.ok(await browser.$('button[aria-label="Permissions: Read only"]').isExisting())
      await profile('steer-rejected')
      await queue().$('button=Steer').click()
      await advance(browser, '500ms')
      await browser.$('[data-steer-status="rejected"]').waitForDisplayed()
      assert.equal((await queue().$$('li')).length, 1)
      await capture(app, 'steer-rejected')
      await profile('ready')
      await queue().$('button=Steer').click()
      await advance(browser, '500ms')
      await browser.$('[data-steer-status="applied"]').waitForDisplayed()
      assert.equal(await queue().isExisting(), false)
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      await capture(app, 'steer-confirmed')
      await queueText('Read-only plan after Stop')
      await browser.$('textarea[aria-label="Message"]').setValue('Keep this draft while stopping')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      assert.equal(
        await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status'),
        'interrupted'
      )
      assert.match(await browser.$('[data-slot="work-control"]').getText(), /Queue paused/)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft while stopping')
      await capture(app, 'stopped-paused-draft')
      await browser.$('button=Resume').click()
      await advance(browser, '500ms')
      assert.equal(await browser.$('button[aria-label="Exit plan mode"]').getAttribute('aria-pressed'), 'true')
      await profile('steer-unavailable')
      assert.equal(await browser.$('button=Steer').isExisting(), false)
      await capture(app, 'plan-and-steer-unavailable')
      await profile('settings-rejected')
      await browser.$('button[aria-label="Permissions: Read only"]').click()
      await browser.keys('ArrowDown')
      await browser.$('[role="menuitemradio"]*=Full access').click()
      await browser.$('p=Settings change was rejected.').waitForExist()
      await browser.$('p=Settings change was rejected.').scrollIntoView()
      assert.equal(await browser.$('button[aria-label="Permissions: Read only"]').isExisting(), true)
      await capture(app, 'settings-rejected')
      await advance(browser)
      assert.equal(await browser.$('button=Run once').isExisting(), false)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      assert.equal(await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status'), 'completed')
      assert.match(await app.text(), /No workspace files were changed/)
      await app.selectSession(saved)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'A separate saved draft')

      // J04 depth reference: provider failure pauses accepted queue until explicit Resume.
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=working&profile=failure&autoplay=0&checks=ready&motion=reduced', origin)
          .href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await queueText('Keep this message after failure')
      await advance(browser)
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      await app.terminal('failed')
      assert.match(await browser.$('[data-slot="work-control"]').getText(), /Queue paused/)
      assert.match(await queue().getText(), /Keep this message after failure/)
      await capture(app, 'failure-paused')
      await advance(browser)
      assert.equal((await browser.$$('[data-turn-status]')).length, 1)
      await browser.$('button=Resume').click()
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      assert.equal(await queue().isExisting(), false)
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      app.result.assertions.push(
        'Captured FIFO options, delete, background drafts, uncertain/rejected/confirmed steering, completion pause, Stop/resume, future modes and read-only Plan, unavailable steer, rejected settings and explicit Resume after failure; native store unchanged and zero provider traffic'
      )
      for (const state of ['paused', 'uncertain']) {
        await browser.url(
          new URL(`/fixtures.html?file=components/composer/work-control&state=${state}&bare=1&motion=reduced`, origin)
            .href
        )
        await browser.$('[data-slot="work-control"]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
    } catch (error) {
      await app.capture('controls-failure')
      await writeFile(join(app.output, 'controls-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runHistory({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'history', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const historyProfile = async (profile) => {
      await tools(browser, true)
      await chooseSelect(browser, 'History scenario', profile)
      await tools(browser, false)
    }
    const lifecycle = async (label) => {
      await tools(browser, true)
      await browser.$(`button=${label}`).click()
      if (label === 'Restart app') await advance(browser, '500ms')
      await browser.$('[data-selection-pending="false"]').waitForExist()
    }
    const top = async () =>
      browser.execute(() => {
        const element = document.querySelector('[data-slot="history-scroll"]')
        element.scrollTop = 0
        element.dispatchEvent(new Event('scroll'))
      })
    const anchor = async (id) =>
      browser.execute((id) => {
        const element = document.querySelector(`[data-turn-id="${id}"]`)
        return element.getBoundingClientRect().top
      }, id)
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.selectSession(saved)
      assert.equal((await browser.$$('[data-turn-status]')).length, 3)
      await capture(app, 'latest-three')
      const first = await browser.$('[data-turn-id]').getAttribute('data-turn-id')
      await top()
      await browser.$('[data-slot="history-edge"]*=Loading older messages').waitForDisplayed()
      let beforeY = await anchor(first)
      await capture(app, 'older-loading')
      await browser.execute(() => {
        const element = document.querySelector('[data-slot="history-scroll"]')
        element.scrollTop += 64
        element.dispatchEvent(new Event('scroll'))
      })
      beforeY = await anchor(first)
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-turn-status]')).length, 4)
      assert.ok(Math.abs((await anchor(first)) - beforeY) <= 2, 'prepend preserves the visible Turn anchor')
      await capture(app, 'older-prepended')
      await historyProfile('older-failure')
      await top()
      await advance(browser, '500ms')
      await browser.$('[data-slot="history-edge"]').$('button=Retry').waitForDisplayed()
      assert.equal((await browser.$$('[data-turn-status]')).length, 4)
      await capture(app, 'older-retry')
      await historyProfile('ready')
      await browser.$('[data-slot="history-edge"]').$('button=Retry').click()
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-turn-status]')).length, 5)
      await historyProfile('provider-unavailable')
      assert.equal((await browser.$$('[data-turn-status]')).length, 5)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
      await capture(app, 'history-without-provider')
      await historyProfile('read-only')
      await capture(app, 'saved-session-read-only')
      await historyProfile('ready')
      await app.newSession()
      await app.selectSession(saved)
      assert.equal((await browser.$$('[data-turn-status]')).length, 3, 'reopening starts at the latest three Turns')
      await top()
      await browser.$('[data-slot="history-edge"]*=Loading older messages').waitForDisplayed()
      await app.newSession()
      await app.selectSession(saved)
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-turn-status]')).length, 3, 'an old selection read cannot prepend')
      assert.equal(await browser.$('[data-slot="history-edge"]*=Loading older messages').isExisting(), false)
      await capture(app, 'reselected-latest-three')
      await app.newSession()
      await advance(browser, '500ms')
      await app.send('Continue safely after a restart')
      const active = (await app.identity()).session
      const turn = (await app.identity()).turn
      const draft = browser.$('textarea[aria-label="Message"]')
      await draft.setValue('Queued work survives restart')
      await draft.click()
      await browser.keys('Enter')
      await advance(browser, '500ms')
      await lifecycle('Reload renderer')
      assert.equal((await app.identity()).session, active)
      assert.equal((await app.identity()).turn, turn)
      assert.equal((await browser.$$('[data-turn-status]')).length, 1)
      assert.equal(await app.state(), 'working')
      await capture(app, 'renderer-reconnected')
      await advance(browser)
      await browser.$('button=Run once').waitForDisplayed()
      await browser.$('button=Run once').click()
      await browser.$('[data-response-submitted="true"]').waitForExist()
      await lifecycle('Restart app')
      await app.terminal('interrupted')
      assert.equal(await browser.$('button=Run once').isExisting(), false)
      await browser.$('[data-slot="history-recovery"]').$('button=Continue').waitForDisplayed()
      assert.match(await browser.$('[data-slot="queued-messages"]').getText(), /Queued work survives restart/)
      assert.match(await browser.$('[data-slot="work-control"]').getText(), /Queue paused/)
      assert.match(
        await browser.$('[data-slot="request-receipt"]').getText(),
        /The answer may not have reached the provider/
      )
      assert.match(await browser.$('[data-slot="request-receipt"]').getText(), /No longer answerable/)
      await browser.$('[data-slot="history-recovery"]').scrollIntoView({ block: 'center' })
      await capture(app, 'restart-interrupted')
      await historyProfile('continuation-failure')
      await browser.$('[data-slot="history-recovery"]').$('button=Continue').click()
      assert.equal((await browser.$$('[data-turn-status]')).length, 1)
      await browser.$('p=Could not continue the interrupted Turn. Try again.').waitForExist()
      await capture(app, 'continuation-retry')
      await historyProfile('ready')
      await browser.$('[data-slot="history-recovery"]').$('button=Continue').click()
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      await tools(browser, true)
      await browser.$('input[aria-label="Simulate auto-continue setting"]').click()
      await advance(browser, '500ms')
      await tools(browser, false)
      await lifecycle('Restart app')
      await browser.$('[data-slot="history-recovery"]').$('button=Continue now').waitForDisplayed()
      assert.match(await browser.$('[data-slot="history-recovery"]').getText(), /Continuing in 10s/)
      await capture(app, 'restart-countdown')
      await historyProfile('provider-unavailable')
      assert.equal(await browser.$('[data-slot="history-recovery"]').$('button=Continue now').isEnabled(), false)
      await capture(app, 'blocked-countdown-cancellable')
      await browser.$('[data-slot="history-recovery"]').$('button=Cancel').click()
      for (let step = 0; step < 6; step++) await advance(browser)
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      await capture(app, 'countdown-cancelled')
      await historyProfile('ready')
      await browser.$('[data-slot="history-recovery"]').$('button=Continue').click()
      assert.equal((await browser.$$('[data-turn-status]')).length, 3)
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await lifecycle('Restart app')
      assert.equal(await browser.$('[data-slot="history-recovery"]').isExisting(), false)
      for (let step = 0; step < 6; step++) await advance(browser)
      assert.equal((await browser.$$('[data-turn-status]')).length, 3)
      assert.equal(
        await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status'),
        'interrupted'
      )
      await historyProfile('storage-failure')
      await browser.$('[data-slot="storage-error"]').waitForExist()
      await browser.$('[data-slot="storage-error"]').scrollIntoView()
      assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
      await capture(app, 'storage-failure')
      await historyProfile('runtime-loss')
      await browser.$('[data-slot="runtime-recovery-error"]').waitForExist()
      await browser.$('[data-slot="runtime-recovery-error"]').scrollIntoView()
      await capture(app, 'runtime-cleanup-failure')
      await historyProfile('ready')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      app.result.assertions.push(
        'Latest three Turns, top-edge loading/failure/retry and stable prepend anchor; reselect resets to latest and fences old reads; readable unavailable-provider history; renderer reconnect versus app restart; interrupted Requests, paused queue, continuation retry/countdown/cancel, explicit Stop never restarts, storage/runtime failures; native store unchanged and zero provider traffic'
      )
      for (const state of ['loading', 'retry']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/session-view/history-edge&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-slot="history-edge"]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      for (const state of ['manual', 'blockedCountdown']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/session-timeline/recovery-notice&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-slot="history-recovery"]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
    } catch (error) {
      await app.capture('history-failure')
      await writeFile(join(app.output, 'history-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runProviders({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'providers', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const settings = async () => {
      await browser.$('button[aria-label="Settings"]').click()
      await browser.$('[data-slot="settings-page"]').waitForDisplayed()
      await browser.$('aside[aria-label="Settings pages"]').$('button=Providers').click()
    }
    const closeSettings = async () => {
      await browser.$('button[aria-label="Close settings"]').click()
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
    const pick = async (label) => {
      await browser.$('button[aria-label="Provider"]').click()
      await browser.keys('ArrowDown')
      await browser.$(`[role="menuitemradio"]*=${label}`).click()
      await until(
        async () => (await browser.$('button[aria-label="Provider"]').getText()).includes(label),
        'provider selected'
      )
    }
    const instanceAction = async (id, action) => {
      const trigger = browser.$(`[data-provider-instance="${id}"] button[aria-label^="Actions for "]`)
      await trigger.click()
      const menu = browser.$('[role="menu"][data-state="open"]')
      if (!(await menu.isExisting())) await browser.keys('ArrowDown')
      await menu.$(`[role="menuitem"]=${action}`).click()
    }
    const profile = async (id, value) => {
      await tools(browser, true)
      await chooseSelect(browser, 'Scenario provider instance', id)
      await chooseSelect(browser, 'Provider scenario', value)
      await tools(browser, false)
      await advance(browser, '500ms')
    }
    try {
      await browser.url(new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&motion=reduced', origin).href)
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      assert.match(await browser.$('[data-slot="provider-setup"]').getText(), /Checking Codex/)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
      await capture(app, 'automatic-checking')
      await settings()
      assert.equal((await browser.$$('[data-provider-status="checking"]')).length, 2)
      await capture(app, 'settings-checking')
      await advance(browser, '500ms')
      assert.equal((await browser.$$('[data-provider-status="ready"]')).length, 2)
      await capture(app, 'settings-ready')
      await closeSettings()
      await browser.$('textarea[aria-label="Message"]').setValue('Unsent launch draft')
      await settings()
      await browser.$('button=Add instance').click()
      await browser.$('input[aria-label="Instance name"]').setValue('Work')
      await chooseSelect(browser, 'Instance provider', 'Claude')
      await browser.$('input[aria-label="Configuration directory"]').setValue('/mock/providers/work')
      await capture(app, 'create-instance')
      await browser.$('button=Save instance').click()
      await until(async () => (await browser.$$('[data-provider-instance]')).length === 3, 'new instance shown')
      const ids = await browser.$$('[data-provider-instance]').map((row) => row.getAttribute('data-provider-instance'))
      const work = ids.find((id) => id !== 'default' && id !== 'claude-default')
      assert.ok(work)
      await advance(browser, '500ms')
      await instanceAction(work, 'Edit…')
      await browser.$('input[aria-label="Instance name"]').setValue('Work updated')
      await browser.$('button=Save instance').click()
      await closeSettings()
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Unsent launch draft')
      await pick('Claude · Work updated')
      assert.match(await browser.$('button[aria-label="Model and options, Claude"]').getText(), /Claude Haiku 5.5/)
      await capture(app, 'claude-instance-selected')
      for (const value of ['missing', 'signed-out', 'incompatible', 'failed-refresh']) {
        await profile(work, value)
        assert.match(await browser.$('button[aria-label="Provider"]').getText(), /Work updated/)
        assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
        await capture(app, `launch-${value}`)
        await settings()
        const row = browser.$(`[data-provider-instance="${work}"]`)
        assert.equal(await row.getAttribute('data-provider-status'), value === 'failed-refresh' ? 'failed' : value)
        if (value === 'failed-refresh') assert.match(await row.getText(), /Last known models \(refresh required\)/)
        await capture(app, `settings-${value}`)
        await browser.$('section[aria-label="Providers"] header').$('button=Check again').click()
        assert.equal(await row.getAttribute('data-provider-status'), 'checking')
        await advance(browser, '500ms')
        await closeSettings()
      }
      await profile(work, 'unsupported')
      await browser.$('[data-slot="provider-version-notice"][data-compatibility="unsupported"]').waitForDisplayed()
      await capture(app, 'older-claude')
      await browser.$('button=Dismiss').click()
      assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
      await app.send('Check the mock Claude workspace')
      const claudeSession = (await app.identity()).session
      await capture(app, 'claude-working')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await app.newSession()
      await advance(browser, '500ms')
      await pick('Codex')
      await app.selectSession(claudeSession)
      assert.match(await browser.$('button[aria-label="Model and options, Claude"]').getText(), /Claude Haiku 5.5/)
      await app.send('Follow up using the same Claude instance')
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await settings()
      await instanceAction(work, 'Edit…')
      assert.equal(await browser.$('input[aria-label="Provider command"]').isEnabled(), false)
      await capture(app, 'bound-instance-edit')
      await browser.keys('Escape')
      await browser.$('[data-slot="settings-page"]').waitForDisplayed()
      assert.equal(await browser.$('[role="dialog"]').isExisting(), false)
      await instanceAction(work, 'Remove…')
      await capture(app, 'remove-instance-confirmation')
      await browser.$('button=Remove instance').click()
      await closeSettings()
      assert.equal((await browser.$$('[data-turn-status]')).length, 2)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
      await capture(app, 'removed-instance-history')
      await tools(browser, true)
      await chooseSelect(browser, 'Provider scenario', 'missing')
      await tools(browser, false)
      await advance(browser, '500ms')
      await settings()
      assert.equal(
        await browser.$('[data-provider-instance="default"]').getAttribute('data-provider-status'),
        'missing',
        'scenario tools target the displayed remaining instance after removal'
      )
      await tools(browser, true)
      assert.equal(await browser.$('select[aria-label="Scenario provider instance"]').getValue(), 'default')
      assert.equal(await browser.$('select[aria-label="Provider scenario"]').getValue(), 'missing')
      await chooseSelect(browser, 'Scenario provider instance', 'claude-default')
      await chooseSelect(browser, 'Scenario provider instance', 'default')
      assert.equal(
        await browser.$('select[aria-label="Provider scenario"]').getValue(),
        'missing',
        'returning to an instance retains its actual scenario'
      )
      await chooseSelect(browser, 'Provider scenario', 'ready')
      await tools(browser, false)
      await advance(browser, '500ms')
      assert.equal(await browser.$('[data-provider-instance="default"]').getAttribute('data-provider-status'), 'ready')
      await closeSettings()
      await app.newSession()
      await advance(browser, '500ms')
      await pick('Codex')
      await profile('default', 'unsupported')
      await browser.$('button=Dismiss').click()
      await tools(browser, true)
      await browser.$('button=Restart app').click()
      await advance(browser, '500ms')
      await browser.$('button=Dismiss').waitForDisplayed()
      await capture(app, 'restart-restores-version-warning')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      app.result.assertions.push(
        'Automatic checks, both providers and named instance CRUD, checking/ready/missing/signed-out/incompatible/unsupported/stale-refresh/retry; selected unavailable instance retained, session binding retained across draft switch/removal, older release advisory returns after restart; native store unchanged and zero provider traffic'
      )
      for (const state of ['ready', 'checking', 'stale', 'unsupported', 'signedOut', 'editBound']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/settings/provider-management&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$(state === 'editBound' ? '[role="dialog"]' : '[data-slot="settings-page"]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
    } catch (error) {
      await app.capture('providers-failure')
      await writeFile(join(app.output, 'providers-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runChanges({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'changes', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const panel = () => browser.$('[data-slot="changes-panel"]')
    const profile = async (value) => {
      await tools(browser, true)
      await chooseSelect(browser, 'Changes scenario', value)
      await tools(browser, false)
    }
    const scope = async (label) => {
      await panel().$('header button[aria-haspopup="menu"]').click()
      await browser.keys('ArrowDown')
      await browser.$(`[role="menuitemradio"]*=${label}`).waitForDisplayed()
      await browser.$(`[role="menuitemradio"]*=${label}`).click()
    }
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.selectSession(saved)
      await showChanges(browser)
      await panel().$('section[aria-label="src/workspace-7.ts"]').waitForDisplayed()
      assert.equal((await panel().$$('section')).length, 7)
      await capture(app, 'aggregate-baseline')
      await scope('Turn 7')
      assert.equal((await panel().$$('section')).length, 1)
      assert.match(await panel().getText(), /workspace-7/)
      assert.match(await panel().getText(), /From before Turn 7/)
      await capture(app, 'one-turn')
      await panel().$('button[aria-label="Collapse all"]').click()
      assert.equal(await panel().$('section button').getAttribute('aria-expanded'), 'false')
      await panel().$('button[aria-label="Expand all"]').click()
      await panel().$('button[aria-label="Do not wrap lines"]').click()
      await profile('large')
      await panel().$('button=Load diff').waitForDisplayed()
      await capture(app, 'large-unloaded')
      await panel().$('button=Load diff').click()
      await panel().$('[role="status"]*=Loading file diff').waitForDisplayed()
      await capture(app, 'large-loading')
      await advance(browser, '500ms')
      assert.match(await panel().getText(), /snapshot.*true/)
      assert.match(await panel().getText(), /entry-1198/)
      assert.match(await panel().getText(), /previous-298/)
      await capture(app, 'large-loaded')
      await profile('binary')
      assert.match(await panel().getText(), /Binary file changed/)
      await capture(app, 'binary')
      await profile('empty')
      assert.match(await panel().getText(), /No changes to display/)
      await capture(app, 'empty')
      await profile('failure')
      assert.match(await panel().getText(), /could not be captured/)
      await browser.$('button[aria-label="Close changes"]').click()
      await browser.$('button=Review changes').waitForDisplayed()
      await capture(app, 'capture-failure-in-conversation')
      await (await browser.$$('button=Review changes')).at(-1).click()
      await panel().$('button=Retry').click()
      assert.match(await panel().getText(), /Loading changes/)
      await advance(browser, '500ms')
      assert.equal((await panel().$$('section')).length, 1)
      await capture(app, 'capture-retried')
      await profile('ready')
      await app.newSession()
      await advance(browser, '500ms')
      await app.send('Work without Git')
      const active = (await app.identity()).session
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await panel().$('button=Initialize Git').waitForDisplayed()
      await capture(app, 'no-git')
      await panel().$('button=Initialize Git').click()
      assert.match(await panel().getText(), /Loading changes/)
      await advance(browser, '500ms')
      assert.match(await panel().getText(), /Tracking from before Turn 2/)
      await scope('Turn 1')
      assert.match(await panel().getText(), /before the available Git baseline/)
      assert.equal(await panel().$('button=Retry').isExisting(), false)
      await capture(app, 'earlier-turn-untracked')
      await scope('All changes')
      await app.send('Make tracked changes')
      assert.match(await panel().getText(), /Loading changes/)
      await advance(browser)
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser, '500ms')
      await browser.$('[data-slot="turn-activity-line"]*=Finalizing changes').waitForDisplayed()
      assert.match(await panel().getText(), /Loading changes/)
      await capture(app, 'finalizing-capture')
      await advance(browser)
      await until(
        async () =>
          (await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status')) === 'completed',
        'latest tracked Turn completes'
      )
      assert.equal((await panel().$$('section')).length, 1)
      assert.match(await panel().getText(), /workspace-2/)
      await capture(app, 'tracked-after-initialize')
      await app.selectSession(saved)
      await app.selectSession(active)
      assert.match(await panel().getText(), /Tracking from before Turn 2/)
      await browser.setWindowSize(1040, 750)
      await browser.$('button[aria-label="Hide sidebar"]').click()
      await capture(app, 'narrow-sidebar-hidden')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      app.result.assertions.push(
        'J08: aggregate and Turn scope/counts, baseline attribution, collapse/wrap, empty/large/loading/binary/error/retry, failed checkpoint notice without losing conversation, no Git work and initialization from a new boundary, older Turn stays untracked, finalizing before capture, navigation retention; unchanged native store and zero provider traffic'
      )
      for (const [file, state] of [
        ['changes-panel', 'allChanges'],
        ['changes-panel', 'withoutGit'],
        ['changes-boundary', 'initial'],
        ['changes-boundary', 'initialized'],
        ['changes-boundary', 'binary'],
        ['changes-boundary', 'loadingFile'],
        ['changes-boundary', 'captureFailed']
      ]) {
        await browser.url(
          new URL(`/fixtures.html?file=components/changes-panel/${file}&state=${state}&bare=1&motion=reduced`, origin)
            .href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${file}-${state}`)
      }
    } catch (error) {
      await app.capture('changes-failure')
      await writeFile(join(app.output, 'changes-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runSettings({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'settings', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const page = async (name) => {
      await browser.$('aside[aria-label="Settings pages"]').$(`button=${name}`).click()
    }
    const open = async (name = 'General') => {
      await browser.$('button[aria-label="Settings"]').click()
      await browser.$('[data-slot="settings-page"]').waitForDisplayed()
      await page(name)
    }
    const close = async () => {
      await browser.$('button[aria-label="Close settings"]').click()
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
    const saved = async () => {
      await advance(browser, '500ms')
      await browser.$('[data-save-status="saved"]').waitForExist()
    }
    const detailChoice = async (label, value) => {
      await browser.$(`[aria-label="${label}"]`).$(`button=${value}`).click()
    }
    const settingProfile = async (label, value) => {
      await tools(browser, true)
      await chooseSelect(browser, label, value)
      await tools(browser, false)
    }
    const windowAction = async (label) => {
      await tools(browser, true)
      await browser.$(`button=${label}`).click()
      await tools(browser, false)
    }
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      await app.send('Inspect settings while the work continues')
      const active = (await app.identity()).session
      await open()
      assert.equal(await browser.$('button=Appearance').isExisting(), false)
      assert.equal(await browser.$('button=Notifications').isExisting(), false)
      await capture(app, 'general-working')
      await chooseSelect(browser, 'Title model', JSON.stringify(['claude-default', 'claude-haiku-5-5']))
      await chooseSelect(browser, 'Title reasoning effort', 'high')
      await detailChoice('Preferred editor', 'Cursor')
      await browser.$('button[aria-label="Continue interrupted turns automatically"]').click()
      await browser.$('[data-save-status="saving"]').waitForExist()
      await capture(app, 'saving')
      await saved()
      await page('Session view')
      await detailChoice('Reasoning', 'Hidden')
      await detailChoice('Tool calls', 'Open')
      await detailChoice('Command output', 'Open')
      await saved()
      await capture(app, 'session-detail')
      await close()
      await until(
        async () => (await browser.execute(() => document.activeElement?.getAttribute('aria-label'))) === 'Settings',
        'settings trigger focus restored'
      )
      await advance(browser)
      assert.equal(await browser.$('[data-slot="reasoning-row"]').isExisting(), false)
      assert.match(await browser.$('[data-slot="tool-line"]').getText(), /9143148 Initial demo files/)
      await capture(app, 'detail-applied')
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      await app.terminal('completed')
      await open('Session view')
      await settingProfile('Settings scenario', 'save-failure')
      await detailChoice('Reasoning', 'Open')
      await advance(browser, '500ms')
      await browser.$('[data-save-status="error"]').waitForExist()
      await capture(app, 'save-failure')
      await close()
      await browser.$('button[data-slot="turn-bar"]').click()
      assert.equal(
        await browser.$('[data-slot="reasoning-row"]').isExisting(),
        false,
        'failed settings do not change timeline'
      )
      await open('Session view')
      await settingProfile('Settings scenario', 'ready')
      await browser.$('button=Retry save').click()
      await saved()
      await close()
      await browser.$('button[data-slot="turn-bar"]').click()
      await browser.$('[data-slot="reasoning-row"]').waitForDisplayed()
      await capture(app, 'saved-detail-applied')
      await open()
      assert.equal(await browser.$('select[aria-label="Title reasoning effort"]').getValue(), 'high')
      assert.equal(
        await browser.$('[aria-label="Preferred editor"]').$('button=Cursor').getAttribute('aria-checked'),
        'true'
      )
      await browser.$('button=Open log').click()
      await capture(app, 'log-loading')
      await advance(browser, '500ms')
      await browser.$('pre[aria-label="Error log contents"]').waitForDisplayed()
      await capture(app, 'log-ready')
      await browser.keys('Escape')
      await browser.$('[data-slot="settings-page"]').waitForDisplayed()
      await settingProfile('Local log scenario', 'unavailable')
      await browser.$('button=Open log').click()
      await advance(browser, '500ms')
      await browser.$('button=Retry reading log').waitForDisplayed()
      await capture(app, 'log-failed')
      // Change the scenario after closing the dialog; product retry remains visible when reopened.
      await browser.keys('Escape')
      await settingProfile('Local log scenario', 'ready')
      await browser.$('button=Open log').click()
      await advance(browser, '500ms')
      await browser.$('pre[aria-label="Error log contents"]').waitForDisplayed()
      await browser.keys('Escape')
      await browser.setWindowSize(720, 800)
      await capture(app, 'narrow-general')
      await page('Session view')
      await capture(app, 'narrow-session-view')
      await page('General')
      await browser.setWindowSize(1280, 850)
      await close()
      await app.send('Stop when the window closes')
      await windowAction('Close window')
      await browser.$('button=Reopen window').waitForDisplayed()
      await capture(app, 'window-closed')
      await advance(browser, '500ms')
      await browser.$('button=Reopen window').click()
      assert.equal(
        await (await browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status'),
        'interrupted'
      )
      assert.equal(await browser.$('[data-slot="history-recovery"]').isExisting(), false)
      await open()
      await browser.$('button[aria-label="Keep sessions running when the window closes"]').click()
      await saved()
      await close()
      await app.send('Keep running with the window closed')
      await windowAction('Close window')
      await advance(browser)
      await browser.$('button=Reopen window').click()
      await browser.$('button=Run once').waitForDisplayed()
      assert.equal((await app.identity()).session, active)
      await capture(app, 'window-reopened-working')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await open()
      await tools(browser, true)
      await browser.$('button=Restart app').click()
      await advance(browser, '500ms')
      await open()
      assert.equal(
        await browser
          .$('button[aria-label="Keep sessions running when the window closes"]')
          .getAttribute('aria-checked'),
        'true'
      )
      assert.equal(
        await browser.$('select[aria-label="Title model"]').getValue(),
        JSON.stringify(['claude-default', 'claude-haiku-5-5'])
      )
      await capture(app, 'settings-after-restart')
      await close()
      const composerFocused = () =>
        browser.execute(() => document.activeElement?.matches('textarea[aria-label="Message"]'))
      await browser.$('textarea[aria-label="Message"]').click()
      await until(composerFocused, 'composer focused before Settings shortcut')
      await browser.keys(['Meta', ','])
      const openedSettings = browser.$('[data-slot="settings-page"]')
      await openedSettings.waitForDisplayed()
      await browser.keys('Escape')
      await openedSettings.waitForExist({ reverse: true })
      await until(composerFocused, 'composer focus restored after Settings shortcut')
      await tools(browser, true)
      await chooseSelect(browser, 'Scenario provider instance', 'claude-default')
      await chooseSelect(browser, 'Provider scenario', 'signed-out')
      await tools(browser, false)
      await advance(browser, '500ms')
      await open()
      assert.match(await browser.$('[data-slot="settings-page"]').getText(), /selected model is unavailable/)
      await capture(app, 'title-model-unavailable')
      await close()
      await app.newSession()
      await advance(browser, '500ms')
      await app.send('Fallback title from the selected model')
      const fallbackSession = (await app.identity()).session
      await advance(browser)
      const fallbackRow = await browser.$(`[data-session-row-id="${fallbackSession}"]`).getText()
      assert.match(fallbackRow, /Fallback title from the selected model/)
      assert.doesNotMatch(fallbackRow, /Working on/)
      assert.match(await browser.$('button[aria-label="Model and options, Codex"]').getText(), /GPT-6 Luna/)
      await capture(app, 'title-fallback')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      for (const state of ['general', 'saving', 'saveFailed', 'titleUnavailable', 'log', 'logFailed']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/settings/application-settings&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      app.result.assertions.push(
        'J10: M1 Settings pages, active count, global title model/editor, autosave and failure preserving committed timeline, retry, detail preferences, log read/failure, narrow navigation, focus return, both window-close policies, restart retained settings; native store unchanged and zero provider traffic'
      )
    } catch (error) {
      await app.capture('settings-failure')
      await writeFile(join(app.output, 'settings-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runAttachments({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'attachments', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const selectFiles = async (names, takeCapture) => {
      await browser.$('button[aria-label="Attach file"]').click()
      await browser.$('[role="dialog"]').waitForDisplayed()
      for (const name of names) await browser.$(`[aria-label="Select ${name}"]`).click()
      if (takeCapture) {
        await browser.keys(['Meta', 'ArrowDown'])
        assert.equal(
          await browser.$('[data-turn-status]').isExisting(),
          false,
          'picker blocks background Session navigation'
        )
        await browser.keys(['Meta', ','])
        assert.equal(
          await browser.$('[data-slot="settings-page"]').isExisting(),
          false,
          'picker blocks Settings shortcut'
        )
        await capture(app, 'selection')
      }
      await browser.$('button=Attach selected').click()
    }
    const browserFileEvent = async (kind, name, type) => {
      // Exercise the browser intake boundary with synthetic metadata. No OS file or clipboard is opened.
      await browser.execute(
        (kind, name, type) => {
          const transfer = new DataTransfer()
          transfer.items.add(new File(['mock sample'], name, { type }))
          const target = document.querySelector('textarea[aria-label="Message"]')
          if (kind === 'paste')
            target.dispatchEvent(
              new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: transfer })
            )
          else target.dispatchEvent(new DragEvent(kind, { bubbles: true, cancelable: true, dataTransfer: transfer }))
        },
        kind,
        name,
        type
      )
    }
    const preview = async (name, text) => {
      await browser.$(`button[aria-label="Inspect ${name}"]`).click()
      await browser.$('[role="dialog"]').waitForDisplayed()
      if (text) assert.match(await browser.$('[role="dialog"]').getText(), text)
    }
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await selectFiles(['sidebar.png', 'request.pdf', 'notes.md'], true)
      assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
      await capture(app, 'preparing')
      await advance(browser, '500ms')
      await preview('sidebar.png', /Selected file/)
      await browser.$('img[alt="Preview of sidebar.png"]').waitForDisplayed()
      await capture(app, 'image-preview')
      await browser.keys('Escape')
      await preview('request.pdf', /Simulated extracted document text/)
      await capture(app, 'document-preview')
      await browser.keys('Escape')
      await browser.$('button[aria-label="Remove notes.md"]').click()
      await browser.$('textarea[aria-label="Message"]').setValue('Inspect the attached files')
      await app.selectSession(saved)
      await app.newSession()
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Inspect the attached files')
      await browser.$('button[aria-label="Inspect request.pdf"]').waitForDisplayed()
      await browserFileEvent('dragenter', 'dropped.png', 'image/png')
      await browser.$('[data-slot="attachment-drop-overlay"]').waitForDisplayed()
      await capture(app, 'drop-overlay')
      await browserFileEvent('drop', 'dropped.png', 'image/png')
      await browser.$('[data-slot="attachment-drop-overlay"]').waitForExist({ reverse: true })
      await browserFileEvent('paste', 'pasted.png', 'image/png')
      await selectFiles(['brief.docx', 'unreadable.txt', 'archive.zip'])
      await advance(browser, '500ms')
      assert.equal(await browser.$('button[aria-label="Send"]').isEnabled(), false)
      assert.match(await browser.$('[data-slot="attachment-feedback"]').getText(), /unreadable.txt/)
      assert.match(await browser.$('[data-slot="attachment-feedback"]').getText(), /unsupported/)
      await capture(app, 'preparation-failed')
      await preview('unreadable.txt', /could not be read/)
      await capture(app, 'failed-preview')
      await browser.keys('Escape')
      await browser.$('button[aria-label="Remove archive.zip"]').click()
      await tools(browser, true)
      await browser.$('button=Make attachments readable').click()
      await tools(browser, false)
      await browser.$('button[aria-label="Retry unreadable.txt"]').click()
      await advance(browser, '500ms')
      await preview('brief.docx', /Simulated extracted document text/)
      await browser.keys('Escape')
      await preview('dropped.png', /Dropped file/)
      await browser.keys('Escape')
      await preview('pasted.png', /Pasted file/)
      await browser.keys('Escape')
      await capture(app, 'ready-to-send')
      await browser.$('button[aria-label="Send"]').click()
      await browser.$('[data-slot="saved-attachments"]').waitForDisplayed()
      const active = (await app.identity()).session
      assert.equal((await browser.$$('[data-slot="saved-attachments"] button')).length, 6)
      assert.equal((await browser.$$('[data-slot="composer"] [aria-label="Attachments"] li')).length, 0)
      await preview('request.pdf', /Saved with message/)
      await browser.keys(['Meta', 'n'])
      assert.equal((await app.identity()).session, active, 'attachment preview blocks New Session shortcut')
      await capture(app, 'saved-document')
      await browser.keys('Escape')
      await selectFiles(['notes.md'])
      await advance(browser, '500ms')
      assert.match(await browser.$('[data-slot="attachment-feedback"]').getText(), /cannot be queued/)
      await capture(app, 'queued-attachment-unavailable')
      await browser.$('button[aria-label="Remove notes.md"]').click()
      await advance(browser)
      await browser.$('button=Run once').click()
      await advance(browser)
      await browser.$('[data-question-request] button[aria-label="Cancel request"]').click()
      await advance(browser)
      await app.terminal('completed')
      await browser.$('button[aria-label="Settings"]').click()
      await browser.$('aside[aria-label="Settings pages"]').$('button=General').click()
      await browser.$('[aria-label="Preferred editor"]').$('button=Cursor').click()
      await advance(browser, '500ms')
      await browser.$('button[aria-label="Close settings"]').click()
      await browser.$('button[aria-label="Open README.md in your editor"]').click()
      await browser.$('[data-editor-status="pending"]').waitForDisplayed()
      await capture(app, 'editor-opening')
      await advance(browser, '500ms')
      assert.match(await browser.$('[data-slot="editor-attempt"]').getText(), /Opened in Cursor/)
      assert.match(await browser.$('[data-slot="editor-attempt"]').getText(), /\/mock\/workspaces\/.*\/README.md/)
      await tools(browser, true)
      await chooseSelect(browser, 'Editor scenario', 'unavailable')
      await tools(browser, false)
      await browser.$('button[aria-label="Open README.md in your editor"]').click()
      await advance(browser, '500ms')
      await browser.$('[data-editor-status="error"]').waitForDisplayed()
      await capture(app, 'editor-failed')
      await tools(browser, true)
      await chooseSelect(browser, 'Editor scenario', 'ready')
      await tools(browser, false)
      await browser.$('button=Retry editor').click()
      await advance(browser, '500ms')
      await browser.$('[data-editor-status="success"]').waitForDisplayed()
      await app.selectSession(saved)
      await app.selectSession(active)
      await browser.$('[data-slot="saved-attachments"]').scrollIntoView({ block: 'center' })
      await capture(app, 'saved-attachments')
      await tools(browser, true)
      await browser.$('button=Restart app').click()
      await advance(browser, '500ms')
      assert.equal((await app.identity()).session, active)
      assert.equal((await browser.$$('[data-slot="saved-attachments"] button')).length, 6)
      await preview('request.pdf', /Saved with message/)
      await browser.keys('Escape')
      await selectFiles(['notes.md'])
      await advance(browser, '500ms')
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), '')
      await browser.$('button[aria-label="Send"]').click()
      await until(
        async () => (await browser.$$('[data-slot="saved-attachments"]')).length === 2,
        'attachment-only follow-up saved'
      )
      await capture(app, 'attachment-only')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      await browser.setWindowSize(840, 800)
      await browser.$('button[aria-label="Hide sidebar"]').click()
      await preview('notes.md', /Saved with message/)
      await capture(app, 'narrow-saved-preview')
      await browser.keys('Escape')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      for (const state of ['selection', 'document', 'failed', 'preparing', 'saved', 'drop', 'editorFailed']) {
        await browser.url(
          new URL(`/fixtures.html?file=components/attachments/attachments&state=${state}&bare=1&motion=reduced`, origin)
            .href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      app.result.assertions.push(
        'J07: select, synthetic browser drop/paste metadata, prepare/image/document preview, removal, unsupported/unreadable failure/retry, draft navigation, send/saved attachment inspection, attachment-only follow-up, restart, captured editor preference and editor failure/retry; queue/steer attachments explicitly unavailable; native store unchanged and zero provider traffic'
      )
    } catch (error) {
      await app.capture('attachments-failure')
      await writeFile(join(app.output, 'attachments-failure-dom.html'), await browser.getPageSource())
      throw error
    } finally {
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist()
    }
  })
  return app.result
}

async function runRevert({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'revert', 'ordinary', false, 'mock')
  await app.run(async () => {
    const { browser } = app
    const origin = await browser.getUrl()
    await browser.$('[data-selection-pending="false"]').waitForExist()
    const before = savedState(app)
    const panel = () => browser.$('[data-slot="changes-panel"]')
    const scope = async (label) => {
      await panel().$('header button[aria-haspopup="menu"]').click()
      await browser.keys('ArrowDown')
      await browser.$(`[role="menuitemradio"]*=${label}`).click()
    }
    const profile = async (value) => {
      await tools(browser, true)
      await chooseSelect(browser, 'Revert scenario', value)
      await tools(browser, false)
    }
    const turnIds = () =>
      browser.execute(() =>
        [...document.querySelectorAll('[data-turn-id]')].map((node) => node.getAttribute('data-turn-id'))
      )
    try {
      await browser.url(
        new URL('/mock.html?scenario=m1&stage=launch&autoplay=0&checks=ready&motion=reduced', origin).href
      )
      await browser.$('[data-selection-pending="false"]').waitForExist()
      await browser.setWindowSize(1280, 850)
      const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
      await browser.setWindowSize(2560 - inner.width, 1700 - inner.height)
      const saved = await browser.$('[data-session-row-id]').getAttribute('data-session-row-id')
      await app.selectSession(saved)
      await browser.$('textarea[aria-label="Message"]').setValue('Keep this draft after Revert')
      const originalTurns = await turnIds()
      assert.equal(originalTurns.length, 3)
      await showChanges(browser)
      await panel().$('section[aria-label="src/workspace-7.ts"]').waitForDisplayed()
      await scope('Turn 6')
      await panel().$('button=Revert…').click()
      await browser.$('[data-revert-phase="inspect"]').waitForDisplayed()
      assert.match(await browser.$('[role="dialog"]').getText(), /2 turns · 0 queued messages/)
      assert.match(await browser.$('[aria-label="Affected files"]').getText(), /workspace-6/)
      assert.match(await browser.$('[aria-label="Affected files"]').getText(), /workspace-7/)
      await browser.keys(['Meta', 'n'])
      assert.equal((await app.identity()).session, saved)
      await capture(app, 'inspect')
      await browser.$('[role="dialog"]').$('button=Cancel').click()
      assert.deepEqual(await turnIds(), originalTurns)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft after Revert')
      await tools(browser, true)
      await chooseSelect(browser, 'History scenario', 'storage-failure')
      await tools(browser, false)
      await panel().$('button=Revert…').click()
      await browser.$('[data-revert-phase="unavailable"]').waitForDisplayed()
      assert.match(await browser.$('[role="dialog"]').getText(), /storage.*unavailable/i)
      await capture(app, 'storage-unavailable')
      await browser.$('[role="dialog"]').$('button=Close').click()
      await tools(browser, true)
      await chooseSelect(browser, 'History scenario', 'ready')
      await tools(browser, false)
      assert.deepEqual(await turnIds(), originalTurns)
      await tools(browser, true)
      await chooseSelect(browser, 'History scenario', 'read-only')
      await tools(browser, false)
      const overlap = await browser.execute(() => {
        const composer = document.querySelector('[data-slot="composer"]')
        const bounds = composer.getBoundingClientRect()
        const buttons = [...composer.querySelectorAll('button')]
          .map((button) => ({
            label: button.getAttribute('aria-label') || button.textContent,
            rect: button.getBoundingClientRect()
          }))
          .filter(({ rect }) => rect.width && rect.height)
        const problems = []
        for (let i = 0; i < buttons.length; i++) {
          const a = buttons[i]
          if (a.rect.left < bounds.left - 1 || a.rect.right > bounds.right + 1)
            problems.push(`${a.label} outside composer`)
          for (const b of buttons.slice(i + 1)) {
            if (
              Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left) > 1 &&
              Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top) > 1
            )
              problems.push(`${a.label} overlaps ${b.label}`)
          }
        }
        return problems
      })
      assert.deepEqual(overlap, [], 'read-only controls remain distinct with Changes open')
      await capture(app, 'read-only-panel')
      await panel().$('button=Revert…').click()
      await browser.$('[data-revert-phase="unavailable"]').waitForDisplayed()
      assert.match(await browser.$('[role="dialog"]').getText(), /no provider conversation reference/i)
      await capture(app, 'conversation-unavailable')
      await browser.$('[role="dialog"]').$('button=Close').click()
      await tools(browser, true)
      await chooseSelect(browser, 'History scenario', 'ready')
      await tools(browser, false)
      assert.deepEqual(await turnIds(), originalTurns)
      await profile('unsupported')
      await panel().$('button=Revert…').click()
      await browser.$('[data-revert-phase="unavailable"]').waitForDisplayed()
      assert.match(await browser.$('[role="dialog"]').getText(), /rollback is unavailable/)
      assert.equal(await browser.$('[role="dialog"]').$('button=Revert').isExisting(), false)
      await capture(app, 'unsupported')
      await browser.$('[role="dialog"]').$('button=Close').click()
      assert.deepEqual(await turnIds(), originalTurns)
      await profile('provider-default')
      await panel().$('button=Revert…').click()
      await browser.$('[role="dialog"]').$('button=Revert').click()
      await browser.$('[data-revert-phase="backing-up"]').waitForDisplayed()
      await capture(app, 'backing-up')
      await browser.keys('Escape')
      assert.equal(await browser.$('[data-revert-phase="backing-up"]').isExisting(), true)
      await advance(browser, '500ms')
      await browser.$('[data-revert-phase="restoring"]').waitForDisplayed()
      await capture(app, 'restoring')
      await advance(browser, '500ms')
      await browser.$('[data-revert-phase="success"]').waitForDisplayed()
      await capture(app, 'success')
      await browser.$('[role="dialog"]').$('button=Close').click()
      assert.equal((await app.identity()).session, saved)
      const retained = await turnIds()
      assert.equal(retained.includes(originalTurns[1]), false)
      assert.equal(retained.includes(originalTurns[2]), false)
      assert.equal(retained.includes(originalTurns[0]), true)
      assert.equal((await panel().$$('section')).length, 5)
      assert.equal(await panel().$('section[aria-label="src/workspace-6.ts"]').isExisting(), false)
      assert.equal(await panel().$('section[aria-label="src/workspace-7.ts"]').isExisting(), false)
      assert.equal(await browser.$('textarea[aria-label="Message"]').getValue(), 'Keep this draft after Revert')
      await capture(app, 'restored-world')
      await tools(browser, true)
      await browser.$('button=Restart app').click()
      await advance(browser, '500ms')
      assert.equal((await app.identity()).session, saved)
      const restarted = await turnIds()
      assert.equal(restarted.length, 3, 'restart opens the latest three retained Turns')
      assert.deepEqual(restarted.slice(-retained.length), retained)
      assert.equal(restarted.includes(originalTurns[1]), false)
      assert.equal(restarted.includes(originalTurns[2]), false)
      assert.equal(await panel().isExisting(), false, 'restart recreates the shell with the panel closed')
      await app.send('Continue after the restored point')
      await browser.$('button[aria-label="Stop the agent"]').click()
      await advance(browser, '500ms')
      const nextTurns = await turnIds()
      assert.equal(nextTurns.length, restarted.length + 1)
      assert.equal(nextTurns.includes(originalTurns[1]), false)
      assert.equal(nextTurns.includes(originalTurns[2]), false)
      await capture(app, 'subsequent-work')
      assert.deepEqual(savedState(app), before)
      assert.deepEqual(await app.records(), [])
      for (const state of ['inspect', 'backingUp', 'restoring', 'success', 'unavailable']) {
        await browser.url(
          new URL(
            `/fixtures.html?file=components/changes-panel/revert-flow&state=${state}&bare=1&motion=reduced`,
            origin
          ).href
        )
        await browser.$('[data-fixture-root]').waitForExist()
        await capture(app, `fixture-${state}`)
      }
      await browser.url(
        new URL(
          '/fixtures.html?file=components/composer/composer-responsive&state=readOnlyPanel&bare=1&motion=reduced',
          origin
        ).href
      )
      await browser.$('[data-fixture-root]').waitForExist()
      await capture(app, 'fixture-read-only-panel')
      app.result.assertions.push(
        'J09 breadth only: inspect affected files and later conversation, cancel unchanged, unsupported provider refusal, simulated backup/restore, coherent history/Changes pruning, retained draft, restart and subsequent work; unchanged native store and zero provider traffic. No real restore or backup claimed; C3 remains open.'
      )
    } catch (error) {
      await app.capture('revert-failure')
      await writeFile(join(app.output, 'revert-failure-dom.html'), await browser.getPageSource())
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
  const cases = {
    pilot: runMockPilot,
    conversation: runConversation,
    projects: runProjects,
    controls: runWorkControl,
    history: runHistory,
    providers: runProviders,
    changes: runChanges,
    settings: runSettings,
    attachments: runAttachments,
    revert: runRevert
  }
  assert.ok(!only || cases[only], `Unknown mock journey: ${only}`)
  const results = []
  for (const [name, execute] of Object.entries(cases)) {
    if (only && only !== name) continue
    results.push(await execute({ service, binary, run }))
    await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
  }
}
