import assert from 'node:assert/strict'
import { readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { armRuntimeErrorTrap, assertNoRuntimeErrors } from './steps/session-steps.mjs'

export async function sideChat(app, shot) {
  const { browser, control } = app
  await armRuntimeErrorTrap(browser)
  const stream = (reply, approval, sideEdit = false) =>
    writeFile(
      join(control, 'measure-stream.json'),
      JSON.stringify({ reply, approval, sideEdit, fragments: 2, perTick: 2, intervalMs: 48 })
    )
  const side = '[data-slot="side-chat"]'
  const main = '[data-slot="session-view"]'
  const draft = () => browser.$('textarea[aria-label="Message"]')
  const field = () => browser.$('textarea[aria-label="Side chat message"]')
  const ask = async (text) => {
    await field().setValue(text)
    const send = browser.$(side + ' button[aria-label="Send"]')
    await send.waitForEnabled()
    await send.click()
  }
  const starts = async () =>
    (await app.records())
      .filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
      .map((r) => r.message.params)
  const close = async () => {
    await browser.$('[data-panel-tab="side-chat"]').moveTo()
    await browser.$('button[aria-label="Close Side chat"]').click()
  }
  const open = async () => {
    await browser.$('[data-slot="panel-open-page"]').$('button*=Side chat').click()
    await field().waitForDisplayed()
  }
  await app.setup()
  await stream('Checking the request handler.', true)
  await app.gate('interrupt-terminal')
  await app.send('Review the request handler.')
  await until(async () => (await app.text()).includes('Checking the request handler.'), 'main streaming')
  const parent = (await app.identity()).session
  await draft().setValue('Keep the original draft')
  await browser.$('button[aria-label="Show side panel"]').click()
  await open()
  await shot(app, 'side-empty')
  await stream('Checking the side question.', true, true)
  await ask('Where is the timeout configured?')
  await until(async () => (await starts()).length === 2, 'independent Send')
  const [first, second] = await starts()
  assert.notEqual(first.threadId, second.threadId)
  assert.match(second.input[0].text, /temporary side chat/)
  assert.match(second.input[0].text, /Checking the request handler/)
  assert.doesNotMatch(second.input[0].text, /Keep the original draft/)
  await app.gate('measure-approval')
  const approval = '[aria-label="Approval request"]'
  await browser.$(side + ' ' + approval).waitForDisplayed()
  await browser.$(main + ' ' + approval).waitForDisplayed()
  await shot(app, 'side-approvals')
  await field().setValue('Hold this question')
  await browser.$('button[aria-label="Close side panel"]').click()
  const pending = () => browser.$('button[aria-label="Side chat needs your answer"]')
  await pending().waitForDisplayed()
  await app.newSession()
  assert.equal(await pending().isExisting(), false)
  await app.selectSession(parent, { expand: false })
  await pending().click()
  await browser.$(side + ' ' + approval).waitForDisplayed()
  assert.equal(await field().getValue(), 'Hold this question')
  assert.equal(await draft().getValue(), 'Keep the original draft')
  assert.equal((await starts()).length, 2)
  await browser.$(side + ' ' + approval + ' button[aria-label="Run once"]').click()
  await browser.$(side + ' ' + approval).waitForExist({ reverse: true })
  assert.ok(await browser.$(main + ' ' + approval).isDisplayed())
  const changed = () => readFile(join(app.workspace, 'side-version.txt'), 'utf8')
  await until(
    async () => /^git version/.test(await changed().catch(() => '')),
    'side command changed the shared workspace'
  )
  await close()
  await browser.$('button=Cancel').click()
  await rm(join(control, 'measure-approval'))
  await browser.$(side + ' button[aria-label="Stop the agent"]').click()
  await browser.$(side + ' [data-turn-status="interrupted"]').waitForExist()
  assert.equal(await app.state(), 'working')
  await browser.$(main + ' ' + approval + ' button[aria-label="Run once"]').click()
  await stream('The handler uses a **30 second** timeout.', false)
  await ask('Explain the timeout.')
  await until(async () => (await browser.$(side).getText()).includes('30 second'), 'side follow-up streams')
  await app.gate('continue')
  await browser.$(side).$('button=Add to main draft').waitForDisplayed()
  await browser.$(side + ' [data-turn-status="completed"]').waitForExist()
  await shot(app, 'side-answered')
  await browser
    .$(side + ' [data-turn-status="completed"]')
    .$('button=Add to main draft')
    .click()
  await browser.$('button[aria-label="Remove quote 1"]').click()
  assert.equal(await draft().getValue(), 'Keep the original draft')
  await field().setValue('My side draft')
  await browser.$('button[aria-label="Close side panel"]').click()
  const rects = () =>
    browser.execute(() => {
      const col = document.querySelector('textarea[aria-label="Message"]').getBoundingClientRect()
      const card = document.querySelector('[role="dialog"][aria-label="Session details"]')?.getBoundingClientRect()
      return { x: col.x, right: col.right, card: card?.x, width: card?.width }
    })
  const size = await browser.getWindowSize()
  const row = () => browser.$('button[aria-label^="Open Side chat,"]')
  const inspect = async (narrow, name) => {
    const before = await rects()
    await browser.$('button[aria-label^="Session details"]').click()
    await row().waitForDisplayed()
    await shot(app, name, { keepFocus: true })
    const after = await rects()
    app.result.assertions.push(JSON.stringify({ name, narrow, before, after }))
    assert.ok(
      narrow
        ? Math.abs(before.x - after.x) < 1 && Math.abs(before.right - after.right) < 1
        : after.x < before.x && after.right <= after.card,
      JSON.stringify({ before, after })
    )
  }
  await browser.$('button[aria-label="Hide sidebar"]').click()
  await browser.setWindowSize(1420, 850)
  await inspect(false, 'side-details')
  await browser.keys('Escape')
  await row().waitForExist({ reverse: true })
  if (process.platform === 'win32' || process.platform === 'linux') {
    await browser.setWindowSize(960, 840)
    await inspect(true, 'side-details-caption')
    await browser.keys('Escape')
    await row().waitForExist({ reverse: true })
  }
  await browser.setWindowSize(820, 840)
  await inspect(true, 'side-details-narrow')
  await row().click()
  await field().waitForDisplayed()
  await browser.setWindowSize(size.width, size.height)
  assert.equal(await field().getValue(), 'My side draft')
  await browser.$('button[aria-label="Close side panel"]').click()
  await browser.execute(() => {
    const node = document.querySelector('[data-slot="session-view"] [data-slot="assistant-message"][data-quotable] p')
    document.activeElement?.blur?.()
    const range = document.createRange()
    range.selectNodeContents(node)
    const selection = getSelection()
    selection.removeAllRanges()
    selection.addRange(range)
    node.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }))
  })
  await browser.$('button=Ask in side chat').click()
  await field().waitForDisplayed()
  await browser.$(side + ' button[aria-label="Remove quote 1"]').click()
  assert.equal(await field().getValue(), 'My side draft')
  await close()
  await browser.$('button=Undo (10s)').click()
  await until(async () => (await field().getValue()) === 'My side draft', 'undo returns the side draft')
  await browser.$(side).$('button=Add to main draft').waitForDisplayed()
  await close()
  await browser.$('button=Undo (10s)').waitForExist({ reverse: true, timeout: 15000 })
  await open()
  assert.equal(await field().getValue(), '')
  assert.equal(await browser.$(side + ' [data-turn-status]').isExisting(), false)
  assert.match(await changed(), /^git version/)
  assert.equal((await starts()).length, 3)
  assert.equal(await draft().getValue(), 'Keep the original draft')
  await rm(join(control, 'continue'))
  await writeFile(join(app.workspace, 'side-version.txt'), 'protected')
  await stream('Checking whether this is allowed.', true, true)
  await ask('Try the command again.')
  await app.gate('measure-approval')
  await browser.$(side + ' ' + approval + ' button[aria-label="Decline"]').click()
  await browser.$(side + ' ' + approval).waitForExist({ reverse: true })
  await app.gate('continue')
  await browser.$(side + ' [data-turn-status="completed"]').waitForExist()
  assert.equal(await changed(), 'protected')
  assert.equal((await starts()).length, 4)
  await assertNoRuntimeErrors(browser, 'side-chat')
  app.result.assertions.push(
    'Independent thread, simultaneous approvals, isolated Stop, follow-up, command and denial, Session switch, quotes, wide and narrow details, discard, Undo and expiry without extra sends.'
  )
}
