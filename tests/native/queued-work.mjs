import assert from 'node:assert/strict'
import { rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { jsonLines, showModelList, until, steerKeys } from './codex-app.mjs'
import { inspect, passiveStartup } from './durable-history.mjs'
import { codexImage, pastePhoto } from './attachments.mjs'
import { seedPlan } from './work-modes.mjs'

const message = (app) => app.browser.$('textarea[aria-label="Message"]')
const queue = (app) => app.browser.$('[data-slot="queued-messages"]')
const stored = (app, id) => inspect(app).history.sessions.find((session) => session.id === id)
const starts = async (app) =>
  (await app.records()).filter((record) => record.direction === 'out' && record.message.method === 'turn/start')

// The composer ignores Enter while it refuses new work, for example while a provider check is in
// flight; a working Turn shows that only as Stop without its "Enter to queue" hint. Press Enter
// once the composer accepts the draft and has focus, as a reader would after seeing the hint.
const acceptsDraft =
  '[data-slot="tooltip-trigger"][aria-label="Stop the agent"], button[aria-label="Queue"]:not([disabled])'

export async function enqueue(app, text, count) {
  await message(app).setValue(text)
  await message(app).click()
  await until(
    async () =>
      (await app.browser.$(acceptsDraft).isExisting()) &&
      (await app.browser.execute(() => document.activeElement?.matches('textarea[aria-label="Message"]'))),
    'composer accepts the draft'
  )
  await app.browser.keys('Enter')
  await until(
    async () => (await queue(app).$$('li[aria-label^="Queued message "]')).length === count,
    `${count} queued messages`
  )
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

async function chooseModel(app, label) {
  await app.browser.$('button[aria-label="Model and options, Codex"]').click()
  await showModelList(app.browser)
  await app.browser.$(`[role="option"]*=${label}`).click()
}

export async function nextModel(app) {
  await app.setup()
  await app.gate('continue')
  await app.send('Start with the default model')
  await lastTurn(app, 1, 'completed')
  await rm(join(app.control, 'continue'))
  const id = (await app.identity()).session
  const trigger = app.browser.$('button[aria-label="Model and options, Codex"]')
  const slider = () => app.browser.$('[role="slider"][aria-label="Effort"]')
  const selected = (model, effort) => {
    const value = stored(app, id)?.nextModelSelection
    return value?.model === model && value.effort === effort
  }

  await chooseModel(app, 'Alternate')
  await until(() => selected('alternate', 'low'), 'model change uses the new catalog default')
  await slider().waitForDisplayed()
  await slider().click()
  await app.browser.keys('End')
  await until(() => selected('alternate', 'high'), 'next effort saved')
  await until(async () => (await slider().getAttribute('aria-valuetext')) === 'High', 'new reasoning effort shown')
  await app.appearance('saved-session-new-effort')
  await app.browser.keys('Escape')
  await until(async () => (await trigger.getText()).includes('High'), 'picker shows the committed next effort')

  await app.send('Direct follow-up with Alternate high')
  await lastTurn(app, 2, 'working')
  await trigger.click()
  await slider().waitForDisplayed()
  await slider().click()
  await app.browser.keys('Home')
  await until(() => selected('alternate', 'low'), 'next effort saved while work runs')
  await app.browser.keys('Escape')
  await enqueue(app, 'Queued follow-up with Alternate low', 1)
  const accepted = stored(app, id).queue.entries[0]
  assert.equal(accepted.modelSelection.model, 'alternate')
  assert.equal(accepted.modelSelection.effort, 'low')
  assert.match(await queue(app).getText(), /Alternate · Low/)

  await chooseModel(app, 'Scripted Codex model')
  await until(() => selected('scripted-model', 'low'), 'future sends return to the original model')
  assert.deepEqual(stored(app, id).queue.entries, [accepted])
  await app.gate('continue')
  await lastTurn(app, 3, 'completed')
  assert.deepEqual(
    (await starts(app)).map(({ message: { params } }) => [params.model, params.effort]),
    [
      ['scripted-model', 'low'],
      ['alternate', 'high'],
      ['alternate', 'low']
    ]
  )
  assert.ok(selected('scripted-model', 'low'))
  await app.close()
  await app.open()
  await app.selectSession(id)
  // The name comes from the catalog, which the check at launch reads again.
  await until(
    async () =>
      /Scripted Codex model · Low/.test(await app.browser.$('button[aria-label="Model and options, Codex"]').getText()),
    'the saved selection is shown by its catalog name after relaunch'
  )
  assert.ok(selected('scripted-model', 'low'))
  app.result.assertions.push(
    'Saved Session chooses the next model and effort independently of active and accepted queued work',
    'Ordinary follow-up and queued follow-up reach the peer with separate captured model and effort, and the latest selection survives relaunch'
  )
}

/** Guidance shows as the user's message inside the steered Turn, with its delivery under it. */
async function steerReceipt(app, status, text) {
  await until(async () => {
    for (const message of await app.browser.$$(`[data-slot="turn-work"] [data-steer-status="${status}"]`)) {
      if ((await message.isDisplayed()) && (await message.getText()).includes(text)) return true
    }
    return false
  }, `${status} steer message`)
}

const modelPopover = '[data-slot="popover-content"]'
const queuePanel = '[data-slot="queued-messages"]'

async function captureRegion(app, id, selector, source = 'app') {
  const { browser } = app
  await browser.$(selector).waitForDisplayed()
  for (const theme of ['light', 'dark']) {
    // The region can re-render between its first display and this read; read it again until present.
    const bounds = await until(
      () =>
        browser.execute(
          (selector, dark) => {
            document.documentElement.classList.toggle('dark', dark)
            document.documentElement.dataset.motion = 'reduced'
            for (const animation of document.getAnimations()) {
              if (animation.effect?.getTiming().iterations !== Infinity) {
                try {
                  animation.finish()
                } catch {
                  // Detached element.
                }
              }
            }
            const { x, y, width, height } = document.querySelector(selector).getBoundingClientRect()
            return { rect: { x, y, width, height }, viewport: { width: innerWidth, height: innerHeight } }
          },
          selector,
          theme === 'dark'
        ),
      `${id} region in view`
    )
    const name = `gen19-${source}-${id}-${theme}`
    app.result.gen19Captures ??= {}
    app.result.gen19Captures[`${name}.png`] = bounds
    await app.capture(name)
  }
}

async function captureWorkControlFixtures(app, file, states) {
  const { browser } = app
  const origin = await browser.getUrl()
  try {
    for (const [id, fixture, selector] of states) {
      const url = new URL('/fixtures.html', origin)
      url.search = new URLSearchParams({
        file: `components/${file}`,
        state: fixture,
        bare: '1',
        motion: 'reduced'
      })
      await browser.url(url.href)
      await browser.$('[data-fixture-root]').waitForExist()
      await captureRegion(app, id, selector, 'fixture')
    }
  } finally {
    await browser.url(origin)
    await browser.$('[data-engine-ready="true"]').waitForExist()
  }
}

export function captureSteeringReceiptFixtures(app) {
  return captureWorkControlFixtures(app, 'session-timeline/user-message', [
    ['steer-applied', 'steerDelivery', '[data-steer-status="applied"]'],
    ['steer-rejected', 'steerDelivery', '[data-steer-status="rejected"]']
  ])
}

/** UI commands, durable store and real Codex adapter; only the external peer is scripted. */
export async function queuedWork(app) {
  await app.setup()
  await app.send('Start the queue fixture')
  await app.partial()
  const id = (await app.identity()).session
  await enqueue(app, 'First durable follow-up', 1)
  await captureRegion(app, 'queue-steer', queuePanel)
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
  await until(
    async () => (await queue(app).$$('li[aria-label^="Queued message "]')).length === 2,
    'deleted middle queued entry'
  )
  const expected = [before.queue.entries[0], before.queue.entries[2]]
  assert.deepEqual(stored(app, id).queue.entries, expected)
  // Queued rows name the effort as a word, as the composer does (GEN-293).
  const effort = before.turns[0].modelSelection.effort
  const effortWord = effort === 'xhigh' ? 'Extra high' : effort.charAt(0).toUpperCase() + effort.slice(1)
  assert.ok((await queue(app).getText()).includes(`Scripted Codex model · ${effortWord}`))
  assert.ok((await queue(app).getText()).includes(before.turns[0].runtimeMode))
  await until(() => queue(app).$('button=Steer').isDisplayed(), 'Codex is ready to steer the active Turn')
  const guidance = 'Limit the work to the current file'
  await pastePhoto(app, 'direct.png')
  await message(app).setValue(guidance)
  await app.browser.keys(steerKeys)
  await steerReceipt(app, 'applied', guidance)
  assert.equal(await message(app).getValue(), '', 'admitted steering clears only the submitted draft')
  assert.deepEqual(stored(app, id).queue.entries, expected)

  const promoted = 'Apply this queued guidance now'
  await pastePhoto(app, 'promoted.png')
  await pastePhoto(app, 'detail.png')
  await enqueue(app, promoted, 3)
  const withPromotion = stored(app, id).queue.entries
  const promote = () => queue(app).$('li[aria-label="Queued message 3 of 3"]').$('button=Steer')
  await app.gate('steer-refuse')
  await promote().click()
  await steerReceipt(app, 'rejected', promoted)
  await captureRegion(app, 'steer-rejected', '[data-steer-status="rejected"]')
  assert.deepEqual(stored(app, id).queue.entries, withPromotion, 'a rejected steer keeps the queued entry')
  await rm(join(app.control, 'steer-refuse'))
  await promote().click()
  await steerReceipt(app, 'applied', promoted)
  assert.deepEqual(stored(app, id).queue.entries, expected, 'applied steering consumes precisely the promoted entry')
  const steerTraffic = (await app.records()).filter(
    (record) => record.direction === 'out' && record.message.method === 'turn/steer'
  )
  const start = (await starts(app))[0].message.params
  assert.deepEqual(
    steerTraffic.map(({ message: { params } }) => [params.threadId, params.expectedTurnId, params.input[0].text]),
    [guidance, promoted, promoted].map((text) => [start.threadId, 'native-turn', text])
  )
  for (const {
    message: { params }
  } of steerTraffic) {
    const photos = params.input.filter((block) => block.type === 'image')
    assert.deepEqual(photos, params.input[0].text === guidance ? [codexImage] : [codexImage, codexImage])
  }
  for (const name of ['direct.png', 'promoted.png', 'detail.png']) {
    await app.browser.$(`[data-steer-status="applied"] button[aria-label="Inspect ${name}"]`).waitForDisplayed()
  }
  assert.equal((await starts(app)).length, 1, 'steering never starts a new Turn')
  await captureRegion(app, 'steer-applied', '[data-steer-status="applied"]')
  const permissions = app.browser.$('button[aria-label^="Permissions:"]')
  assert.equal(await permissions.isEnabled(), true)
  await permissions.click()
  await app.browser.keys('ArrowDown')
  const readOnly = app.browser.$('[role="menuitemradio"]*=Read only')
  await readOnly.waitForDisplayed()
  await readOnly.click()
  await until(() => stored(app, id).nextWorkModes?.runtimeMode === 'read-only', 'next-message read-only mode')
  assert.deepEqual(stored(app, id).queue.entries, expected, 'next mode preserves accepted entries')
  await chooseModel(app, 'Alternate')
  await app.browser.$('[role="slider"][aria-label="Effort"]').waitForDisplayed()
  await captureRegion(app, 'model-effort', modelPopover)
  await app.browser.keys('Escape')
  await chooseModel(app, 'Scripted Codex model')
  await until(() => stored(app, id).nextModelSelection?.model === 'scripted-model', 'original model restored')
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

  await rm(join(app.control, 'continue'))
  // Plan has no control (D-60); a Session saved in Plan still queues instead of steering.
  await seedPlan(app, id)
  await app.send('Start a Plan without steering')
  await lastTurn(app, 4, 'working')
  await message(app).setValue('Queue this while Plan works')
  await app.browser.keys(steerKeys)
  await until(
    async () => (await queue(app).$$('li[aria-label^="Queued message "]')).length === 1,
    'Plan needs queued follow-up'
  )
  assert.equal(await queue(app).$('button=Steer').isExisting(), false)
  await captureRegion(app, 'queue-only', queuePanel)
  assert.equal(
    (await app.records()).filter((record) => record.direction === 'out' && record.message.method === 'turn/steer')
      .length,
    steerTraffic.length
  )
  await app.gate('continue')
  await lastTurn(app, 5, 'completed')
  await captureWorkControlFixtures(app, 'composer/composer', [
    ['model-effort', 'codexSessionEffortPanel', modelPopover]
  ])
  await captureWorkControlFixtures(app, 'composer/work-control', [
    ['queue-steer', 'queueOne', queuePanel],
    ['queue-only', 'queueInsteadOfSteer', queuePanel]
  ])

  app.result.assertions.push(
    'Native enqueue/delete captures durable selection and work modes; changing next permission mode preserves accepted entries and their provider policy; FIFO creates exactly one Turn per retained message while Settings is open; navigation and background completion preserve unsent drafts',
    'Codex Default steers a photo draft and a queued two-photo message on the exact active Turn; rejection keeps the queue and acceptance removes precisely the promoted message',
    'A Codex Session saved in Plan queues a draft and shows no Steer action'
  )
}

/** Queue the first message while Stop still waits for the provider's terminal event. */
export async function queueDuringStop(app) {
  await app.setup()
  const first = 'Stop this reply with an empty queue'
  const next = 'Wait for my explicit Resume'
  await app.send(first)
  await app.partial()
  const id = (await app.identity()).session
  // GEN-378: one Escape only says how to stop; the second one stops this Turn.
  await message(app).click()
  await app.browser.keys('Escape')
  const hint = app.browser.$('[data-slot="composer-reason"]')
  await until(async () => (await hint.getText()) === 'Press Esc again to stop', 'first Escape asks for another')
  assert.equal(await app.state(), 'working')
  await app.capture('escape-armed')
  await app.browser.keys('Escape')
  await lastTurn(app, 1, 'stopping')
  assert.equal(stored(app, id).queue.entries.length, 0)
  await message(app).setValue(next)
  await message(app).click()
  await app.browser.keys('Enter')
  await until(async () => (await queue(app).getText()).includes(next), 'first message queued during Stop')
  const held = stored(app, id).queue
  assert.equal(held.paused, true)
  assert.deepEqual(
    held.entries.map((entry) => entry.text),
    [next]
  )
  assert.equal(await app.browser.$('button=Resume').isEnabled(), false)
  await app.gate('interrupt-terminal')
  await lastTurn(app, 1, 'interrupted')
  await until(async () => app.browser.$('button=Resume').isEnabled(), 'Resume available after Stop')
  await app.close()
  const before = await app.records()
  await app.open()
  const startup = await passiveStartup(app, before)
  await app.selectSession(id)
  assert.deepEqual(await app.records(), startup)
  assert.deepEqual(stored(app, id).queue, held)
  assert.equal((await starts(app)).length, 1)
  await app.appearance('first-queue-after-stop')
  await app.gate('continue')
  await app.browser.$('button=Resume').click()
  await lastTurn(app, 2, 'completed')
  assert.deepEqual(
    (await starts(app)).map(({ message }) => message.params.input[0].text),
    [first, next]
  )
  assert.equal(stored(app, id).queue.entries.length, 0)
  app.result.assertions.push(
    'The first message queued during Stop survived restart and reached the peer once on Resume'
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
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await lastTurn(app, 1, 'stopping')
  assert.match(await message(app).getAttribute('placeholder'), /Resume/)
  assert.equal(await queue(app).$('button=Steer').isExisting(), false)
  assert.equal(await app.browser.$('button=Resume').isEnabled(), false)
  assert.equal((await starts(app)).length, 1)
  assert.equal(stored(app, id).queue.paused, true)
  await app.appearance('queue-stopping')
  await app.gate('interrupt-terminal')
  await lastTurn(app, 1, 'interrupted')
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
  assert.equal(
    await app.browser.$('[data-slot="history-recovery"]').isExisting(),
    false,
    'a paused queue has no competing restart offer'
  )
  assert.deepEqual(stored(app, id).queue.entries, [accepted])
  assert.equal(stored(app, id).queue.paused, true)
  assert.match(await queue(app).getText(), /Queue paused/)
  await app.appearance('queue-restarted-paused')
  await app.browser.$('button=Resume').click()
  await lastTurn(app, 2, 'working')
  // This peer opens an approval on resume. Its initial focus belongs to the card.
  await until(
    () =>
      app.browser.execute(() =>
        document.activeElement?.matches('[data-slot="request-card"][aria-label="Approval request"]')
      ),
    'the resumed approval takes focus before typing a follow-up'
  )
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

/** Two senders race for one queue and repeat their own call with the same request ID. */
export async function agentSender(app, shot) {
  await app.setup()
  await app.send('Review incoming work')
  await app.partial()
  const target = (await app.identity()).session
  const senders = new Map()
  const events = async (stage) =>
    (await jsonLines(join(app.control, 'peer.jsonl'))).filter((entry) => entry.stage === stage)
  for (const name of ['migration', 'rollout']) {
    const text = 'Review the ' + name
    await writeFile(
      join(app.control, name + '.json'),
      JSON.stringify({
        session_id: target,
        message: text,
        mode: 'queue',
        request_id: 'review'
      })
    )
    await app.newSession()
    await app.setup()
    const title = 'Plan the ' + name
    await app.send(title)
    senders.set(name, { title, text, id: (await app.identity()).session })
  }
  await until(async () => (await events('sender-ready')).length === 2, 'both senders are working')
  await app.gate('send-together')
  const calls = await until(async () => {
    const rows = await events('message-call')
    if (rows.length === 4) return rows.map((row) => row.value)
  }, 'two bounded calls and two replays')
  for (const name of senders.keys()) {
    const [first, again] = calls
      .filter((call) => call.name === name)
      .map((call) => call.reply.body.result.structuredContent)
    assert.equal(first.delivery, 'queued')
    assert.equal(first.replayed, false)
    assert.equal(again.replayed, true)
    assert.equal(again.message_id, first.message_id)
  }
  await app.selectSession(target, { expand: false })
  const link = '[data-slot="message-sender"] button'
  await until(async () => (await queue(app).$$(link)).length === 2, 'both queued senders visible')
  const entries = stored(app, target).queue.entries
  assert.equal(entries.length, 2)
  const order = entries.map((entry) => entry.text)
  assert.deepEqual(
    [...order].sort(),
    [...senders.values()].map((s) => s.text)
  )
  await shot('agent-queue')
  await app.gate('interrupt-terminal')
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await lastTurn(app, 1, 'interrupted')
  await app.close()
  const before = await app.records()
  await app.open()
  await passiveStartup(app, before)
  await app.selectSession(target, { expand: false })
  await until(async () => (await queue(app).$$(link)).length === 2, 'both senders restored')
  assert.deepEqual(stored(app, target).queue.entries, entries)
  assert.equal((await starts(app)).length, 3)
  await app.gate('continue')
  await app.browser.$('button=Resume').click()
  await lastTurn(app, 3, 'completed')
  assert.deepEqual(
    (await starts(app)).map(({ message }) => message.params.input[0].text),
    ['Review incoming work', ...[...senders.values()].map((s) => s.title), ...order]
  )
  const links = () => app.browser.$$('[data-slot="user-message"] ' + link)
  await until(async () => (await links()).length === 2, 'both senders in history')
  await shot('agent-message')
  for (const [index, text] of order.entries()) {
    const source = [...senders.values()].find((s) => s.text === text)
    const from = (await links())[index]
    assert.equal(await from.getText(), source.title)
    await from.click()
    await until(async () => (await app.identity()).session === source.id, 'sender opens from history')
    if (index === 0) await app.selectSession(target, { expand: false })
  }
  assert.equal((await starts(app)).length, 5)
  app.result.assertions.push(
    'Two concurrent senders with the same request ID, two scoped replays, two literal deliveries in stored order after Resume, both links survive restart without new work.'
  )
}
