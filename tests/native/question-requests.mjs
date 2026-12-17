import assert from 'node:assert/strict'
import { rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { captureStore, crash, inspect, passiveStartup } from './durable-history.mjs'

const card = (app) => app.browser.$('[data-question-request]')
const receipt = (app) => app.browser.$('[data-question-receipt]')
const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)
const replies = async (app) =>
  (await app.records()).filter((record) => record.direction === 'out' && record.message.result?.answers)

async function start(app) {
  await app.setup()
  await app.send('Ask for the fixture choices')
  await card(app).waitForDisplayed()
  const id = (await app.identity()).session
  assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
  assert.equal(await card(app).$('button[aria-label="Cancel request"]').isExisting(), false)
  assert.equal(await card(app).$('button=Next').isEnabled(), false)
  assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), false)
  assert.equal(await app.browser.$(`[data-session-row-id="${id}"]`).getAttribute('data-session-state'), 'needs-answer')
  return id
}

async function answerDraft(app) {
  await card(app).$('[role="radio"]*=Amber').click()
  await card(app).$('[role="radio"]*=Circle').waitForDisplayed()
  await card(app).$('input[aria-label="Your answer"]').setValue('violet-lantern')
}

async function submit(app, id) {
  await card(app).$('button=Submit').click()
  await app.browser.$('[data-question-request][data-response-submitted="true"]').waitForExist()
  await until(async () => (await replies(app)).length === 1, 'one native question response')
  const native = (await replies(app))[0].message
  assert.equal(native.id, 7, 'the numeric native RPC identity is preserved')
  assert.deepEqual(native.result, {
    answers: { color: { answers: ['Amber'] }, shape: { answers: ['violet-lantern'] } }
  })
  const request = stored(app, id).requests[0]
  assert.equal(request.status, 'pending', 'admission and local submission do not resolve a question')
  assert.equal(request.responseSubmitted, true)
  assert.equal(await receipt(app).isExisting(), false)
  assert.equal(await card(app).$('button=Sending…').isEnabled(), false)
}

async function resize(app, width) {
  await app.browser.setWindowSize(width, 850)
  const inner = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
  await app.browser.setWindowSize(width * 2 - inner.width, 1700 - inner.height)
}

/** Same native source/engine/adapter as ordinary work; only the external Codex process is scripted. */
export async function questionAnswers(app) {
  const id = await start(app)
  await app.appearance('question-required')
  await answerDraft(app)
  await app.newSession()
  await app.selectSession(id)
  assert.equal(await card(app).$('input[aria-label="Your answer"]').getValue(), 'violet-lantern')
  await card(app).$('button=Color').click()
  assert.equal(await card(app).$('[role="radio"]*=Amber').getAttribute('aria-checked'), 'true')
  await card(app).$('button=Shape').click()
  await resize(app, 760)
  await app.appearance('question-draft-narrow')
  await resize(app, 1280)
  await submit(app, id)
  await app.appearance('question-submitting')
  await captureStore(app, 'question-submitting-store')

  // Reload loses local drafts, but the accepted answer is authoritative saved data.
  await app.reload()
  await app.selectSession(id)
  await card(app).$('button=Color').click()
  assert.equal(await card(app).$('[role="radio"]*=Amber').getAttribute('aria-checked'), 'true')
  await card(app).$('button=Shape').click()
  assert.equal(await card(app).$('input[aria-label="Your answer"]').getValue(), 'violet-lantern')
  assert.equal(await card(app).$('input[aria-label="Your answer"]').isEnabled(), false)
  await app.gate('resolution')
  await until(async () => (await app.text()).includes('Resolution notification sent.'), 'native closure observed')
  await receipt(app).waitForDisplayed()
  const closed = stored(app, id)
  assert.equal(closed.turns[0].status, 'working')
  assert.equal(closed.requests[0].status, 'expired')
  assert.equal(closed.requests[0].uncertain, true)
  assert.equal(await card(app).isExisting(), false)
  await app.browser.$('button[aria-label="Settings"]').click()
  await app.gate('continue')
  await until(() => stored(app, id).turns[0].status === 'completed', 'Turn completes while Settings is open')
  await app.browser.$('button[aria-label="Close settings"]').click()
  await app.terminal('completed')
  assert.equal(await card(app).isExisting(), false)
  assert.equal((await app.browser.$$('[data-question-receipt]')).length, 1)
  const text = await receipt(app).getText()
  assert.match(text, /Color: Amber/)
  assert.match(text, /Shape: violet-lantern/)
  // A submitted answer whose response path closed reads as sent and unconfirmed (question-requests spec).
  assert.match(text, /Answer sent · Delivery unconfirmed/)
  assert.doesNotMatch(text, /Resolved/)
  assert.equal(stored(app, id).requests[0].uncertain, true)
  assert.equal((await replies(app)).length, 1)
  assert.equal(await app.browser.$(`[data-session-row-id="${id}"]`).getAttribute('data-session-state'), 'completed')
  await app.appearance('question-completed-unconfirmed')
  await writeFile(join(app.output, 'question-store.json'), JSON.stringify(inspect(app), null, 2))
  await captureStore(app, 'question-settled-store')

  // Recent Codex versions also ask through an async agentMessage in Default.
  await rm(join(app.control, 'continue'))
  await app.gate('async-question')
  await app.send('Ask a nonblocking question.')
  await card(app).waitForDisplayed()
  assert.equal((await app.browser.$$('[data-question-request]')).length, 1)
  assert.equal(await app.browser.$('[data-slot="live-task-list"]').isExisting(), false)
  assert.doesNotMatch(await app.text(), /Duplicate markdown question/)
  await app.appearance('question-async')
  await card(app).$('[role="radio"]*=Blue').click()
  await card(app).$('button=Submit').waitForDisplayed()
  const input = card(app).$('input[aria-label="Your answer"]')
  await input.waitForDisplayed()
  await input.setValue('Hexagon')
  await card(app).$('button=Submit').click()
  await until(() => stored(app, id).requests[1]?.status === 'resolved', 'async answer acknowledged')
  const steers = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/steer')
  assert.equal(steers.length, 1)
  assert.equal(steers[0].message.params.input[0].text, 'Which color?\nBlue\n\nWhich shape?\nHexagon')
  await app.gate('continue')
  await until(() => stored(app, id).turns[1]?.status === 'completed', 'async question Turn completes')
  assert.equal(await card(app).isExisting(), false)
  assert.doesNotMatch(await app.text(), /Duplicate markdown question/)
  app.result.assertions.push(
    'Required choice/Other uses exact native RPC and values once; partial drafts survive navigation; accepted answers survive renderer reload; Settings does not stop work; outcome-less native closure and a completed Turn never invent answer confirmation; one inspectable uncertain receipt and no duplicate approval card'
  )
}

export async function questionStop(app) {
  const id = await start(app)
  await answerDraft(app)
  await submit(app, id)
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await until(async () => (await app.state()) === 'stopping', 'question Turn stopping')
  assert.equal(await card(app).isExisting(), false)
  assert.match(await receipt(app).getText(), /Cancelled/)
  assert.match(await receipt(app).getText(), /violet-lantern/)
  assert.match(await receipt(app).getText(), /The answer may not have reached the provider/)
  await app.appearance('question-stopping-uncertain')
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted')
  await app.close()
  const before = await app.records()
  await app.open()
  const startup = await passiveStartup(app, before)
  await app.selectSession(id)
  assert.deepEqual(await app.records(), startup, 'reading cancelled question sends no answer or Turn')
  assert.equal(stored(app, id).requests[0].status, 'cancelled')
  assert.equal(stored(app, id).requests[0].uncertain, true)
  assert.equal((await replies(app)).length, 1)
  await app.appearance('question-stopped-restarted')
  app.result.assertions.push(
    'Stop cancels the Request separately from a native question cancellation, keeps submitted answers uncertain and readable, and restart does not retry an answer or resume work'
  )
}

export async function questionRestart(app) {
  const id = await start(app)
  await answerDraft(app)
  await submit(app, id)
  await app.appearance('question-before-crash')
  await crash(app)
  const before = await app.records()
  await app.open()
  const startup = await passiveStartup(app, before)
  await app.selectSession(id)
  assert.deepEqual(await app.records(), startup, 'expired question is read without replay')
  const request = stored(app, id).requests[0]
  assert.equal(request.status, 'expired')
  assert.equal(request.uncertain, true)
  assert.equal(await card(app).isExisting(), false)
  assert.match(await receipt(app).getText(), /Answer sent · Delivery unconfirmed/)
  assert.match(await receipt(app).getText(), /violet-lantern/)
  assert.doesNotMatch(await receipt(app).getText(), /No longer answerable/)
  assert.equal((await replies(app)).length, 1)
  await app.appearance('question-expired-restarted')
  await writeFile(join(app.output, 'recovered-question-store.json'), JSON.stringify(inspect(app), null, 2))
  app.result.assertions.push(
    'Actual host loss expires the live callback; accepted answers remain readable and delivery-uncertain, and a passive restart plus history selection sends no replacement answer or Turn'
  )
}

export async function questionExpiry(app) {
  const id = await start(app)
  await answerDraft(app)
  await app.gate('preclose')
  await receipt(app).waitForExist()
  assert.equal(await card(app).isExisting(), false)
  assert.match(await receipt(app).getText(), /No longer answerable/)
  assert.doesNotMatch(await receipt(app).getText(), /may not have reached|violet-lantern|Resolved/)
  assert.equal(stored(app, id).requests[0].uncertain, false)
  await app.appearance('question-preclosed')
  await app.gate('continue')
  await app.terminal('completed')
  assert.equal((await replies(app)).length, 0)
  app.result.assertions.push(
    'A native closure before submission expires the Request without sending a partial draft or failing the Turn; no uncertain-delivery claim without an accepted answer'
  )
}

/** One native lifecycle case with an accepted answer and two questions left unanswered. */
export async function questionOpenLifecycle(app, capture) {
  const answered = await start(app)
  await answerDraft(app)
  const awaiting = app.browser.$('[data-slot="awaiting-request-row"]')
  assert.match(await awaiting.getText(), /Awaiting answers:\s*2 questions/)
  await capture('question-answer-or-stop')
  await submit(app, answered)
  await app.gate('resolution')
  await receipt(app).waitForDisplayed()
  assert.equal(stored(app, answered).requests[0].status, 'expired')
  assert.equal(stored(app, answered).requests[0].uncertain, true)
  assert.match(await receipt(app).getText(), /Answer sent · Delivery unconfirmed/)
  await app.gate('continue')
  await app.terminal('completed', { expand: false })
  for (const gate of ['resolution', 'continue']) await rm(join(app.control, gate))

  await app.newSession()
  const stopped = await start(app)
  await answerDraft(app)
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await receipt(app).waitForDisplayed()
  assert.equal(await card(app).isExisting(), false)
  assert.match(await receipt(app).getText(), /Cancelled/)
  assert.doesNotMatch(await receipt(app).getText(), /violet-lantern|may not have reached/)
  assert.equal(stored(app, stopped).requests[0].status, 'cancelled')
  assert.equal((await replies(app)).length, 1, 'Stop sends no answer for the open question')
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await rm(join(app.control, 'interrupt-terminal'))

  await app.newSession()
  const lost = await start(app)
  await answerDraft(app)
  await crash(app)
  const before = await app.records()
  await app.open()
  const startup = await passiveStartup(app, before)
  await app.selectSession(lost)
  await receipt(app).waitForDisplayed()
  assert.equal(await card(app).isExisting(), false)
  assert.equal(stored(app, lost).requests[0].status, 'expired')
  assert.match(await receipt(app).getText(), /No longer answerable/)
  assert.doesNotMatch(await receipt(app).getText(), /violet-lantern|may not have reached/)
  assert.equal((await replies(app)).length, 1, 'restart sends no answer for the open question')
  assert.deepEqual(await app.records(), startup, 'opening the expired question sends no provider work')
  app.result.assertions.push(
    'The offered answer was sent once and remained uncertain after native closure. Stop cancelled an unanswered question. Host loss expired an unanswered callback. Neither action sent the unsubmitted draft or invented delivery uncertainty.'
  )
}
