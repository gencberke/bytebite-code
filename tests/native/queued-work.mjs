import assert from 'node:assert/strict'
import { rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { inspect, passiveStartup } from './durable-history.mjs'

const message = (app) => app.browser.$('textarea[aria-label="Message"]')
const queue = (app) => app.browser.$('[data-slot="queued-messages"]')
const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)
const starts = async (app) =>
  (await app.records()).filter((record) => record.direction === 'out' && record.message.method === 'turn/start')

async function enqueue(app, text, count) {
  await message(app).setValue(text)
  await app.browser.$('button[aria-label="Queue"]').click()
  await until(async () => (await queue(app).$$('li')).length === count, `${count} queued messages`)
  assert.equal(await message(app).getValue(), '', 'accepted enqueue clears only its submitted draft')
}

async function lastTurn(app, count, status) {
  await until(async () => {
    const turns = await app.browser.$$('[data-turn-status]')
    return turns.length === count && (await turns.at(-1).getAttribute('data-turn-status')) === status
  }, `${count} Turns; latest ${status}`)
}

async function resize(app, width, height) {
  await app.browser.setWindowSize(width, height)
  const inner = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
  await app.browser.setWindowSize(width * 2 - inner.width, height * 2 - inner.height)
}

/** UI commands, durable store and real Codex adapter; only the external peer is scripted. */
export async function queuedWork(app) {
  await app.setup()
  await app.send('Start the queue fixture')
  await app.partial()
  const id = (await app.identity()).session
  await enqueue(app, 'First durable follow-up', 1)
  await enqueue(app, 'Delete this follow-up', 2)
  await enqueue(app, 'Second durable follow-up', 3)
  const before = stored(app, id)
  assert.deepEqual(
    before.queue.entries.map((entry) => entry.text),
    ['First durable follow-up', 'Delete this follow-up', 'Second durable follow-up']
  )
  for (const entry of before.queue.entries) {
    assert.deepEqual(entry.modelSelection, before.turns[0].modelSelection)
    assert.equal(entry.runtimeMode, before.turns[0].runtimeMode)
    assert.deepEqual(entry.workModes, before.turns[0].workModes)
  }
  await (await queue(app).$$('button[aria-label="Delete queued message"]'))[1].click()
  await until(async () => (await queue(app).$$('li')).length === 2, 'deleted middle queued entry')
  const expected = [before.queue.entries[0], before.queue.entries[2]]
  assert.deepEqual(stored(app, id).queue.entries, expected)
  assert.ok((await queue(app).getText()).includes(`Scripted Codex model · ${before.turns[0].modelSelection.effort}`))
  assert.ok((await queue(app).getText()).includes(before.turns[0].runtimeMode))
  assert.equal(await queue(app).$('button=Steer').isExisting(), false)
  const permissions = app.browser.$('button[aria-label^="Permissions:"]')
  assert.equal(await permissions.isEnabled(), true)
  assert.equal(await app.browser.$('button=Plan').isEnabled(), true)
  await permissions.click()
  await app.browser.keys('ArrowDown')
  const readOnly = app.browser.$('[role="menuitemradio"]*=Read only')
  await readOnly.waitForDisplayed()
  await readOnly.click()
  await until(() => stored(app, id).nextWorkModes?.runtimeMode === 'read-only', 'next-message read-only mode')
  assert.deepEqual(stored(app, id).queue.entries, expected, 'next mode preserves accepted entries')
  await app.browser.$('button[aria-label="Model and options, Codex"]').click()
  assert.match(await app.browser.$('[data-slot="popover-content"]').getText(), /Set when the session starts/)
  assert.equal(await app.browser.$('input[placeholder="Search models"]').isExisting(), false)
  await app.browser.keys('Escape')
  await message(app).setValue('Preserve this unsent draft')
  await app.appearance('queue-captured')
  await resize(app, 760, 850)
  await app.appearance('queue-narrow')
  await resize(app, 1280, 850)
  await app.newSession()
  assert.equal(await queue(app).isExisting(), false)
  await app.selectSession(id)
  assert.equal(await message(app).getValue(), 'Preserve this unsent draft')
  assert.deepEqual(stored(app, id).queue.entries, expected)
  await app.browser.$('button[aria-label="Settings"]').click()
  await app.gate('continue')
  await until(() => {
    const session = stored(app, id)
    return session.turns.length === 3 && session.turns.every((turn) => turn.status === 'completed')
  }, 'FIFO completes while Settings is open')
  await app.browser.$('button[aria-label="Close settings"]').click()
  await lastTurn(app, 3, 'completed')
  assert.equal(await queue(app).isExisting(), false)
  assert.equal(await message(app).getValue(), 'Preserve this unsent draft')
  const traffic = await starts(app)
  assert.deepEqual(
    traffic.map((record) => record.message.params.input[0].text),
    ['Start the queue fixture', 'First durable follow-up', 'Second durable follow-up']
  )
  assert.equal(stored(app, id).queue.entries.length, 0)
  assert.equal(new Set(stored(app, id).turns.map((turn) => turn.id)).size, 3)
  for (const turn of stored(app, id).turns) assert.deepEqual(turn.workModes, before.turns[0].workModes)
  for (const start of traffic) assert.equal(start.message.params.sandboxPolicy.type, 'workspaceWrite')
  await app.appearance('queue-completed')
  await writeFile(join(app.output, 'durable-fifo.json'), JSON.stringify(inspect(app), null, 2))
  app.result.assertions.push(
    'Native enqueue/delete captures durable selection and work modes; changing next permission mode preserves accepted entries and their provider policy; FIFO creates exactly one Turn per retained message while Settings is open; navigation and background completion preserve unsent drafts'
  )
}

export async function queuedRecovery(app) {
  await app.setup()
  await app.send('Work that will be stopped')
  await app.partial()
  const id = (await app.identity()).session
  const conversation = stored(app, id).providerConversationReference
  assert.ok(conversation)
  await enqueue(app, 'Resume this durable message', 1)
  const accepted = stored(app, id).queue.entries[0]
  await message(app).setValue('Preserve my draft through Stop')
  await app.browser.$('[data-slot="work-control"]').$('button=Stop').click()
  await lastTurn(app, 1, 'stopping')
  assert.equal(await app.browser.$('button=Resume').isEnabled(), false)
  assert.equal((await starts(app)).length, 1)
  assert.equal(stored(app, id).queue.paused, true)
  await app.appearance('queue-stopping')
  await app.gate('interrupt-terminal')
  await lastTurn(app, 1, 'interrupted')
  await app.gone()
  await until(async () => app.browser.$('button=Resume').isEnabled(), 'resume after Stop settles')
  assert.equal(await message(app).getValue(), 'Preserve my draft through Stop')
  assert.deepEqual(stored(app, id).queue.entries, [accepted])
  await app.appearance('queue-stopped-paused')
  await app.close()

  // The restart's next resumed Turn uses an external peer failure, not an engine stub.
  app.scenario = 'failure'
  const before = await app.records()
  await app.open()
  await resize(app, 1280, 850)
  const startup = await passiveStartup(app, before)
  await app.selectSession(id)
  assert.deepEqual(await app.records(), startup, 'selecting paused queue does not start work')
  assert.deepEqual(stored(app, id).queue.entries, [accepted])
  assert.equal(stored(app, id).queue.paused, true)
  assert.match(await app.browser.$('[data-slot="work-control"]').getText(), /Queue paused/)
  await app.appearance('queue-restarted-paused')
  await app.browser.$('button=Resume').click()
  await lastTurn(app, 2, 'working')
  await enqueue(app, 'Survive provider failure', 1)
  const afterFailure = stored(app, id).queue.entries[0]
  await app.gate('continue')
  await lastTurn(app, 2, 'failed')
  await app.gone()
  assert.equal((await starts(app)).length, 2)
  assert.deepEqual(stored(app, id).queue.entries, [afterFailure])
  assert.equal(stored(app, id).queue.paused, true)
  await app.appearance('queue-failure-paused')
  await app.close()

  app.scenario = 'ordinary'
  const beforeRetry = await app.records()
  await app.open()
  const retryStartup = await passiveStartup(app, beforeRetry)
  await app.selectSession(id)
  assert.deepEqual(await app.records(), retryStartup, 'restart never resumes paused work itself')
  await app.browser.$('button=Resume').click()
  await until(() => stored(app, id).turns[2]?.status === 'completed', 'resumed queued Turn completes')
  // Restart can restore an older reading anchor; explicitly visit the new Turn.
  const jump = app.browser.$('button=Jump to latest')
  if (await jump.isExisting()) await jump.click()
  await lastTurn(app, 3, 'completed')
  assert.equal((await starts(app)).length, 3)
  assert.equal(stored(app, id).queue.entries.length, 0)
  assert.equal(stored(app, id).providerConversationReference, conversation)
  await app.appearance('queue-recovered')
  await writeFile(join(app.output, 'durable-recovery.json'), JSON.stringify(inspect(app), null, 2))
  await rm(join(app.control, 'continue'))
  app.result.assertions.push(
    'Stop preserves draft and accepted queue, forbids Resume until settled; restart performs only one passive check and keeps queue paused; explicit Resume failure retains later entries; a second explicit Resume keeps the original provider conversation and completes once'
  )
}
