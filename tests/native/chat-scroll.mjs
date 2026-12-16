import assert from 'node:assert/strict'
import { readFile, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { until, waitForHistoryContent } from './codex-app.mjs'

const scroller = '[data-slot="history-scroll"]'
const message = (app) => app.browser.$('textarea[aria-label="Message"]')
const metrics = (app) =>
  app.browser.execute((selector) => {
    const element = document.querySelector(selector)
    return {
      top: element.scrollTop,
      distance: element.scrollHeight - element.clientHeight - element.scrollTop,
      mask: getComputedStyle(element).maskImage
    }
  }, scroller)
const atEnd = (app) => until(async () => Math.abs((await metrics(app)).distance) <= 2, 'following the latest content')
const latestStatus = async (app) => (await app.browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status')

/** Real native UI/IPC/engine/provider flow; DOM execution only observes or scrolls. */
export async function chatScroll(app) {
  await app.setup()
  const prompt = Array.from(
    { length: 32 },
    (_, index) => `Reading anchor ${index + 1}. Keep this paragraph in the transcript.`
  ).join('\n\n')
  await app.send(prompt)
  await app.partial()
  assert.doesNotMatch(
    await app.browser.$('[data-slot="session-view"]').getText(),
    /Current work:|Next turn:|Steering is unavailable for this work/
  )
  // A working Turn says so only in its line above the work, not in a closing line (owner, 2026-11-27).
  assert.equal(await app.browser.$('[data-slot="turn-activity-line"]').isExisting(), false)
  assert.match(await app.browser.$('[data-slot="turn-line"]').getText(), /^Working/)
  const session = (await app.identity()).session
  await app.browser.$('button=Show full message').click()
  await app.browser.execute((selector) => {
    const element = document.querySelector(selector)
    element.scrollTop = element.scrollHeight
    element.dispatchEvent(new Event('scroll'))
  }, scroller)
  await atEnd(app)
  await waitForHistoryContent(app.browser)
  assert.equal((await metrics(app)).mask, 'none', 'the empty padded end does not need a mask')
  await app.appearance('following')
  await app.browser.executeAsync((selector, done) => {
    const element = document.querySelector(selector)
    element.scrollTo({ top: element.scrollHeight - element.clientHeight - 40, behavior: 'instant' })
    requestAnimationFrame(() => requestAnimationFrame(done))
  }, scroller)
  const nearEnd = { ...(await metrics(app)), jumpVisible: await app.browser.$('button=Jump to latest').isExisting() }
  await app.appearance('near-end')
  // Keep exercising the remaining flow before reporting any preservation failure.
  await app.browser.execute((selector) => {
    const element = document.querySelector(selector)
    element.scrollTo({ top: element.scrollHeight, behavior: 'instant' })
  }, scroller)
  await atEnd(app)

  await app.browser.execute((selector) => {
    const element = document.querySelector(selector)
    element.scrollTop = Math.max(0, element.scrollHeight - element.clientHeight - 240)
    element.dispatchEvent(new Event('scroll'))
  }, scroller)
  await app.browser.$('button=Jump to latest').waitForDisplayed()
  const reading = await metrics(app)
  assert.ok(reading.distance >= 200, 'the reader is away from the live end')
  assert.match(reading.mask, /gradient/, 'the reading edge still fades under the composer')
  await app.appearance('reading')
  await app.gate('continue')
  await until(() => app.state().then((status) => status === 'completed'), 'completion while reading older content')
  assert.ok(Math.abs((await metrics(app)).top - reading.top) <= 2, 'settlement does not pull the reader down')
  await app.browser.$('button=Jump to latest').click()
  await atEnd(app)
  await app.browser.$('[data-slot="turn-line"]').waitForDisplayed()
  assert.equal(await app.text(), 'Codex peer finished.')
  assert.equal(await readFile(join(app.workspace, 'ordinary.txt'), 'utf8'), 'ordinary\n')
  await app.appearance('settled-at-end')

  await rm(join(app.control, 'continue'))
  await app.send('A second turn through the same native connection')
  await until(
    async () => (await app.browser.$$('[data-turn-status]')).length === 2 && (await latestStatus(app)) === 'working',
    'second working Turn'
  )
  await until(
    async () => (await app.browser.$$('[data-slot="assistant-message"]')).length >= 2,
    'second streamed reply'
  )
  await atEnd(app)
  const firstMark = app.browser.$('[data-slot="turn-navigator"] button')
  await firstMark.click()
  await until(
    async () => (await firstMark.getAttribute('aria-current')) === 'location' && (await metrics(app)).distance > 100,
    'open the first Turn during the second reply'
  )
  const earlier = await metrics(app)
  await message(app).setValue('Keep my unsent draft')
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await until(async () => (await latestStatus(app)) === 'stopping', 'native Stop admission')
  await app.gate('interrupt-terminal')
  await until(async () => (await latestStatus(app)) === 'interrupted', 'provider confirms Stop')
  assert.equal(await message(app).getValue(), 'Keep my unsent draft')
  assert.ok(
    Math.abs((await metrics(app)).top - earlier.top) <= 2,
    'the selected Turn stays in place when live work stops'
  )
  await app.browser.$('button=Jump to latest').click()
  await atEnd(app)
  await app.appearance('stopped')

  await app.newSession()
  // Inspect the initial view before expansion clicks move the reader away from the end.
  await app.selectSession(session, { expand: false })
  await waitForHistoryContent(app.browser)
  await atEnd(app)
  assert.equal(await app.browser.$('button=Jump to latest').isExisting(), false)
  assert.equal(await message(app).getValue(), 'Keep my unsent draft')
  assert.equal((await app.browser.$$('[data-turn-status]')).length, 2)
  assert.equal((await app.browser.$$('[data-slot="turn-line"][aria-expanded="false"]')).length, 2)
  const traffic = (await app.records()).filter((record) => record.direction === 'out')
  assert.equal(traffic.filter((record) => record.message.method === 'turn/start').length, 2)
  assert.equal(traffic.filter((record) => record.message.method === 'turn/interrupt').length, 1)
  await app.browser.setWindowSize(760, 700)
  await app.appearance('narrow-reselected')
  app.result.scroll = { nearEnd, reading, afterReselect: await metrics(app) }
  app.result.assertions.push(
    'Native streamed reply follows the end; reading older content survives settlement; Jump to latest returns to the end; second Turn uses the same Session; reopening after confirmed Stop lands at the end with both Turns folded and the draft intact; real provider file effect and exact start/interrupt counts'
  )
  assert.equal(nearEnd.jumpVisible, false, 'the existing near-end following zone does not show Jump')
  // GEN-262: a small move up leaves the end at once; the next layout does not pull the reader back.
  assert.ok(nearEnd.distance >= 30, `a small move up stays where the reader put it (distance ${nearEnd.distance})`)
}
