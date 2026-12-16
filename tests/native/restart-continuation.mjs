import assert from 'node:assert/strict'
import { setTimeout } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { crash, inspect } from './durable-history.mjs'

const autoLabel = 'Continue interrupted turns automatically'
const originalText = 'Start work that will be interrupted by an unexpected restart'
const notice = (app) => app.browser.$('[data-slot="history-recovery"]')
const starts = async (app) =>
  (await app.records()).filter((row) => row.direction === 'out' && row.message?.method === 'turn/start')
const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)

async function workingTurn(app, id, count) {
  return until(() => {
    const session = stored(app, id)
    const turn = session?.turns.at(-1)
    if (
      session?.turns.length === count &&
      turn?.status === 'working' &&
      session.providerConversationReference &&
      session.items.some((item) => item.turnId === turn.id && item.providerReference && item.kind !== 'userMessage')
    )
      return turn
    return undefined
  }, `Turn ${count} records provider work and its durable conversation before host loss`)
}

async function reopen(app, id, interrupted) {
  await crash(app)
  await app.open()
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  const offer = notice(app)
  await offer.waitForDisplayed()
  const oldTurn = app.browser.$(`[data-turn-id="${interrupted}"][data-turn-status="interrupted"]`)
  assert.equal(await oldTurn.$('[data-slot="history-recovery"]').isExisting(), true)
  assert.equal(stored(app, id).turns.at(-1).id, interrupted)
}

async function changeAutoContinue(app, enabled) {
  const { browser } = app
  await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Sessions').click()
  const toggle = () => browser.$(`button[aria-label="${autoLabel}"]`)
  await toggle().waitForDisplayed()
  assert.equal(await toggle().getAttribute('aria-checked'), String(!enabled))
  await toggle().click()
  await until(
    async () =>
      (await toggle().getAttribute('aria-checked')) === String(enabled) &&
      (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
    'committed automatic continuation choice'
  )
  await browser.$('button[aria-label="Close settings"]').click()
}

async function verifyResume(app, id, count, conversation) {
  const calls = await until(async () => {
    const value = await starts(app)
    return value.length >= count ? value : undefined
  }, `provider receives ${count} admitted Turns`)
  assert.equal(calls.length, count)
  const input = JSON.stringify(calls.at(-1).message.params.input)
  assert.match(input, /Before repeating anything that changes state, verify it did not take effect/)
  assert.doesNotMatch(input, new RegExp(originalText))
  const recorded = await app.records()
  const resumed = recorded.filter((row) => row.direction === 'out' && row.message?.method === 'thread/resume')
  assert.equal(resumed.length, count - 1)
  assert.ok(resumed.every((row) => row.message.params.threadId === conversation))
  assert.equal(stored(app, id).providerConversationReference, conversation)
}

export async function restartContinuation(app, capture) {
  await app.setup()
  await app.send(originalText)
  const { session: id } = await app.identity()
  const first = await workingTurn(app, id, 1)
  const conversation = stored(app, id).providerConversationReference
  await reopen(app, id, first.id)

  await notice(app).$('button=Continue').waitForDisplayed()
  assert.match(await notice(app).getText(), /work may have taken effect/i)
  assert.equal(await notice(app).$('button=Cancel').isExisting(), false)
  assert.equal((await starts(app)).length, 1)
  await capture('restart-manual')

  await changeAutoContinue(app, true)
  await notice(app).$('button=Continue now').waitForDisplayed()
  assert.match(await notice(app).getText(), /Continuing in (?:10|[0-9])s\b|Continuing…/)
  await capture('restart-countdown')
  await changeAutoContinue(app, false)
  await notice(app).$('button=Continue').waitForDisplayed()
  assert.equal(await notice(app).$('button=Cancel').isExisting(), false)
  assert.equal((await starts(app)).length, 1)

  await changeAutoContinue(app, true)
  await notice(app).$('button=Cancel').click()
  await notice(app).$('button=Continue').waitForDisplayed()
  await setTimeout(10_250)
  assert.equal((await starts(app)).length, 1, 'the cancelled deadline triggered no provider Turn')
  assert.equal(stored(app, id).turns.length, 1)
  await notice(app).$('button=Continue').click()
  await verifyResume(app, id, 2, conversation)
  const second = await workingTurn(app, id, 2)
  await notice(app).waitForExist({ reverse: true })

  // A fresh interrupted Turn gets its own offer. The saved opt-in survives the real app restart.
  await reopen(app, id, second.id)
  await notice(app).$('button=Continue now').waitForDisplayed()
  assert.match(await notice(app).getText(), /Continuing in (?:10|[0-9])s\b|Continuing…/)
  await verifyResume(app, id, 3, conversation)
  await notice(app).waitForExist({ reverse: true })
  await app.gate('continue')
  await until(() => stored(app, id).turns.at(-1)?.status === 'completed', 'automatic continuation completed')
  assert.deepEqual(
    stored(app, id).turns.map(({ status }) => status),
    ['interrupted', 'interrupted', 'completed']
  )
  app.result.assertions.push(
    'Unexpected restart offers the exact interrupted Turn with auto-continue off by default. The saved switch arms and disarms the real deadline. Cancel leaves a manual guarded continuation without replay, and the opt-in survives restart for a new offer that fires on its own.'
  )
}
