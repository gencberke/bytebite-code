import assert from 'node:assert/strict'
import { rm } from 'node:fs/promises'
import { join } from 'node:path'
import { exists, jsonLines, until } from './codex-app.mjs'
import { captureComposerWait, compareComposerWait } from './composer-wait-parity.mjs'
import { inspect } from './durable-history.mjs'

export async function composerRetry(app) {
  const { browser } = app
  const draft = 'Keep this message once.'
  const lostReply = 'drop-send-reply'
  let pendingDesign
  const composer = () => browser.$('[data-slot="composer"]')
  const message = () => composer().$('textarea[aria-label="Message"]')
  const send = () => composer().$('button[aria-label="Send"]')
  const stop = () => composer().$('button[aria-label="Stop the agent"]')
  const activeTurns = () => browser.$$('[data-turn-status="working"]')
  const notice = () => browser.$('[data-slot="toned-notice"][role="alert"]')
  const queue = () => browser.$('[data-slot="queued-messages"]')
  const enter = async () => {
    await message().click()
    await browser.keys('Enter')
  }
  const enterLosingReply = async (holdProbe = false) => {
    await app.gate(lostReply)
    if (holdProbe) await app.gate('hold-version-probe')
    await enter()
    if (holdProbe) {
      try {
        const pending = () => composer().$('button[aria-label="Sending…"][aria-busy="true"]')
        await pending().waitForDisplayed({ timeout: 3000 })
        assert.equal(await pending().isEnabled(), false)
        assert.equal(await message().getValue(), draft, 'the draft stays during the preflight')
        assert.equal(stored().turns.length, 1, 'a pending send has not yet been accepted')
        await enter()
        assert.equal(stored().turns.length, 1, 'a second Enter cannot start a second send')
        pendingDesign = await captureComposerWait(browser, app.output, 'Sending…', draft)
      } finally {
        await rm(join(app.control, 'hold-version-probe'))
      }
    }
    await until(
      async () =>
        !(await exists(join(app.control, lostReply))) &&
        (await activeTurns()).length === 1 &&
        (await notice().isDisplayed()) &&
        (await notice().getText()).includes('The Send reply was lost.'),
      'the accepted Send is working and its receipt did not arrive'
    )
    assert.equal(await message().getValue(), draft, 'the draft is retained after its reply is lost')
    assert.equal(await stop().isEnabled(), true, 'the working Send slot still has Stop')
    assert.equal(await send().isExisting(), false)
    for (const label of ['Retry', 'Queue as new', 'Send as new']) {
      assert.equal(await composer().$(`button=${label}`).isExisting(), false, `${label} did not change the toolbar`)
      assert.equal(await composer().$(`button[aria-label="${label}"]`).isExisting(), false)
    }
  }

  await app.setup()
  await app.gate('continue')
  await app.send('Create a saved Session before retrying a follow-up.')
  await app.terminal('completed', { expand: false })
  const { session: sessionId } = await app.identity()
  const stored = () => inspect(app).history.sessions.find((session) => session.id === sessionId)
  const providerTurns = async () =>
    (await jsonLines(join(app.control, 'peer.jsonl'))).filter((event) => event.stage === 'turn-started').length
  await rm(join(app.control, 'continue'))

  await message().setValue(draft)
  await until(async () => (await send().isDisplayed()) && (await send().isEnabled()), 'the existing Send slot is ready')
  assert.equal(await stop().isExisting(), false)
  await enterLosingReply(true)
  const turns = stored().turns.map((turn) => turn.id)
  assert.equal(turns.length, 2)
  await composer().saveScreenshot(join(app.output, 'working-composer.png'))
  await enterLosingReply()
  await enter()
  await until(async () => (await message().getValue()) === '', 'Enter resolved the original Send receipt')
  assert.equal(await queue().isExisting(), false, 'retry did not enqueue a copy')
  assert.deepEqual(
    stored().turns.map((turn) => turn.id),
    turns
  )
  assert.deepEqual(stored().queue.entries, [])
  await until(async () => (await providerTurns()) === 2, 'the provider started the follow-up once')

  const nextDraft = 'Queue this as a separate follow-up.'
  await message().setValue(nextDraft)
  await enter()
  await until(
    async () => (await queue().isDisplayed()) && (await queue().getText()).includes(nextDraft),
    'normal Enter queues the new text while the Turn works'
  )
  assert.equal(await message().getValue(), '')
  assert.deepEqual(
    stored().queue.entries.map((entry) => entry.text),
    [nextDraft]
  )
  await app.gate('continue')
  await until(async () => (await providerTurns()) === 3, 'the queued Turn started')
  await until(async () => (await activeTurns()).length === 0, 'the queued Turn finished')

  assert.ok(pendingDesign, 'the pending app state was captured')
  await compareComposerWait(browser, app.output, 'codexSessionPendingSend', 'Sending…', draft, pendingDesign)
  app.result.assertions.push(
    'While the version probe is held, Pending Send is visible, the draft stays and a second Enter does not submit.',
    'The existing Send and Stop controls stayed in their original slots. No retry or replacement submit button appeared.',
    'Enter resolved an accepted Send after two lost replies. There was one follow-up Turn and no queue entry until the user entered a new draft.'
  )
}
