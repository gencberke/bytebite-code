import assert from 'node:assert/strict'
import { mkdir, realpath, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { jsonLines, until, steerKeys } from './codex-app.mjs'

const queueText = 'GEN-187 queued in Alpha only'
const steerText = 'GEN-187 rejected steering in Bravo only'
const errorText = 'scripted steer refused'
const stop = 'button[aria-label="Stop the agent"]'
const queue = '[data-slot="queued-messages"]'
const approval = '[aria-label="Approval request"]'
const rejected = '[data-steer-status="rejected"]'
const message = 'textarea[aria-label="Message"]'

export async function prepareConcurrentSessionControls(app) {
  await mkdir(app.control, { recursive: true })
  // A continuous, low-volume stream with time for the UI sequence on a slow runner.
  const stream = { totalBytes: 96 * 1024, fragments: 1536, perTick: 1, intervalMs: 250, approval: true }
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(stream))
  await app.gate('interrupt-terminal')
}

async function installReadGate(browser, sessionId, turnId) {
  await browser.execute(
    (sessionId, turnId) => {
      const original = window.fetch
      const target = window.__TAURI_INTERNALS__.convertFileSrc('read_session_history', 'ipc')
      let release
      const gate = new Promise((resolve) => {
        release = resolve
      })
      const state = { original, release, timing: null }
      window.__concurrentHistoryRead = state
      window.fetch = async function (...args) {
        if (String(args[0]) !== target || state.timing) return original.apply(this, args)
        const sentAt = performance.now()
        const response = await original.apply(this, args)
        const hostRespondedAt = performance.now()
        if (response.ok) {
          const page = await response
            .clone()
            .json()
            .catch(() => null)
          if (!state.timing && page?.sessionId === sessionId && page.entries?.some((entry) => entry.id === turnId)) {
            state.timing = {
              sessionId,
              turnId,
              sequence: page.sequence,
              sentAt,
              hostRespondedAt,
              heldAt: performance.now(),
              deliveredAt: null
            }
            await gate
            state.timing.deliveredAt = performance.now()
          }
        }
        return response
      }
    },
    sessionId,
    turnId
  )
}

const readTiming = (browser) => browser.execute(() => window.__concurrentHistoryRead.timing)

async function releaseRead(browser) {
  await browser.execute(() => {
    const state = window.__concurrentHistoryRead
    if (state) {
      window.fetch = state.original
      state.release()
    }
  })
}

const row = (browser, id) => browser.$(`[data-session-row-id="${id}"] [role="button"]`)

function conversation(browser) {
  return browser.execute(() => {
    const view = document.querySelector('[data-slot="session-view"]')
    const turn = view?.querySelector('[data-session-id][data-turn-status]')
    return {
      sessionId: turn?.dataset.sessionId,
      status: turn?.dataset.turnStatus,
      visible: view?.innerText ?? '',
      draft: view?.querySelector('textarea[aria-label="Message"]')?.value ?? ''
    }
  })
}

async function ready(browser, session, status = 'working') {
  return until(async () => {
    const state = await conversation(browser)
    return state.sessionId === session.session && state.status === status && state.visible.includes(session.prompt)
      ? state
      : false
  }, `${session.name} shows its own ${status} Turn and prompt`)
}

async function select(browser, session, status) {
  await row(browser, session.session).waitForDisplayed()
  await row(browser, session.session).click()
  return ready(browser, session, status)
}

/** Hold only the first-message receipt. The new Session is already running
 * when the reader goes back to another Project. */
async function startWhileLeaving(app, prompt, previous) {
  const { browser } = app
  await browser.$(message).setValue(prompt)
  const send = browser.$('button[aria-label="Send"]')
  await send.waitForEnabled()
  await browser.execute(() => {
    const original = window.fetch
    const ipc = (name) => window.__TAURI_INTERNALS__.convertFileSrc(name, 'ipc')
    const state = { original, reads: 0 }
    const gate = new Promise((resolve) => {
      state.release = resolve
    })
    window.__firstReceipt = state
    window.fetch = async function (...args) {
      const url = String(args[0])
      if (state.resuming && url === ipc('read_session_history')) state.reads++
      const response = await original.apply(this, args)
      if (url === ipc('dispatch') && response.ok && typeof args[1]?.body === 'string') {
        const command = JSON.parse(args[1].body).command
        if (command.kind === 'startSession') {
          state.created = (await response.clone().json()).sessionId
          await gate
        } else if (state.resuming && command.kind === 'selectSession') {
          state.restored = { id: command.sessionId, accepted: (await response.clone().json()).accepted }
        }
      }
      return response
    }
  })
  try {
    await send.click()
    const id = await until(() => browser.execute(() => window.__firstReceipt.created), 'first receipt held')
    await select(browser, previous)
    await browser.execute(() => {
      window.__firstReceipt.resuming = true
      window.__firstReceipt.release()
    })
    const restored = await until(() => browser.execute(() => window.__firstReceipt.restored), 'selection restored')
    assert.deepEqual(restored, { id: previous.session, accepted: true })
    // Keep observing through another rendered fragment after the IPC reply.
    const replyLength = () =>
      browser.execute(() => document.querySelector('[data-slot="assistant-message"]')?.textContent.length ?? 0)
    const before = await replyLength()
    await until(async () => (await replyLength()) > before, 'another fragment reached the open Session')
    await ready(browser, previous)
    assert.equal(await browser.execute(() => window.__firstReceipt.reads), 0, 'the reader kept the loaded history')
    app.result.assertions.push('A late first-message receipt kept the other Project open without reloading history.')
    return id
  } finally {
    await browser.execute(() => {
      const state = window.__firstReceipt
      window.fetch = state.original
      state.release()
      delete window.__firstReceipt
    })
  }
}

async function submitWhileWorking(browser, text, keys) {
  const draft = browser.$(message)
  await draft.setValue(text)
  await draft.click()
  await until(
    () =>
      browser.execute((field) => document.activeElement?.matches(field) && !document.activeElement.readOnly, message),
    'working composer has focus and accepts typing'
  )
  await browser.keys(keys)
}

function onlyOwner(state, text, expected, label) {
  assert.equal((state.visible + state.draft).includes(text), expected, `${label}: ownership of "${text}"`)
}

const journal = (app) => jsonLines(join(app.control, 'peer.jsonl'))

async function activeDeltas(app, threads) {
  const baseline = (await journal(app)).length
  return until(async () => {
    const fresh = (await journal(app)).slice(baseline)
    const seen = new Set(
      fresh
        .filter((record) => record.stage === 'sent' && record.value.method === 'item/agentMessage/delta')
        .map((record) => record.value.params.threadId)
    )
    return threads.every((thread) => seen.has(thread))
  }, `fresh provider deltas from all ${threads.length} expected streams`)
}

export async function concurrentSessionControls(app) {
  const { browser } = app
  await app.setup()

  // Seed only disposable Projects. The UI selects the Project and starts every Session.
  const participants = []
  for (const name of ['Alpha', 'Bravo', 'Charlie']) {
    const folder = join(app.output, `GEN-187 ${name}`)
    await mkdir(folder, { recursive: true })
    const workspace = await realpath(folder)
    await app.seedProject(workspace)
    if (participants.length) await app.newSession()
    await app.chooseProject(`GEN-187 ${name}`)
    const prompt = `GEN-187 ${name} initial stream`
    if (name === 'Charlie') {
      const session = await startWhileLeaving(app, prompt, participants[0])
      await select(browser, { name, session, prompt })
    } else await app.send(prompt)
    await until(async () => (await app.state()) === 'working', `${name} streaming`)
    participants.push({ name, workspace, prompt, ...(await app.identity()) })
  }
  assert.equal(new Set(participants.map(({ session }) => session)).size, 3, 'three Sessions')

  const started = await until(async () => {
    const peer = await journal(app)
    const traffic = await app.records()
    const matched = participants.map((session) => {
      const start = traffic.find(
        ({ direction, message }) =>
          direction === 'out' && message.method === 'turn/start' && message.params.input[0]?.text === session.prompt
      )
      if (!start) return undefined
      const threadId = start.message.params.threadId
      const opened = traffic.find(
        ({ direction, message }) => direction === 'in' && message.result?.threadId === threadId
      )
      const streamed = peer.some(
        ({ stage, value }) =>
          stage === 'sent' && value.method === 'item/agentMessage/delta' && value.params.threadId === threadId
      )
      return opened?.message.result.cwd === session.workspace && streamed ? { ...session, threadId } : undefined
    })
    return matched.every(Boolean) ? matched : false
  }, 'three real provider threads have streamed in three isolated Project folders')

  const [alpha, bravo, charlie] = started
  assert.equal(new Set(started.map(({ threadId }) => threadId)).size, 3, 'three provider threads')
  app.result.participants = started.map(({ name, session, turn, threadId }) => ({ name, session, turn, threadId }))
  await select(browser, alpha)
  const unsent = 'GEN-311 unsent in Alpha'
  await browser.$(message).setValue(unsent)
  await browser.$('button[aria-label="Back"]').click()
  assert.equal((await ready(browser, charlie)).draft, '')
  const forward = browser.$('button[aria-label="Forward"]')
  await forward.waitForEnabled()
  await forward.click()
  assert.equal((await ready(browser, alpha)).draft, unsent)
  await browser.$(message).clearValue()
  app.result.assertions.push('Back and Forward revisit two live Sessions and preserve the unsent draft in Alpha.')
  await installReadGate(browser, charlie.session, charlie.turn)
  try {
    // This switch reads Charlie through the real host. The first response alone is held.
    await row(browser, charlie.session).click()
    const held = await until(() => readTiming(browser), 'real Charlie history page held at renderer IPC')
    app.result.historyRead = held
    const stillHeld = async () => assert.deepEqual(await readTiming(browser), held, 'same host reply is still held')

    await select(browser, alpha)
    await submitWhileWorking(browser, queueText, 'Enter')
    await until(async () => (await browser.$(queue).getText()).includes(queueText), 'Alpha displays its queue')
    assert.equal(await browser.$(message).getValue(), '')
    await stillHeld()

    await app.gate('measure-approval')
    await until(
      async () => (await journal(app)).filter((record) => record.stage === 'approval').length === 3,
      'three real provider approvals'
    )
    await select(browser, bravo)
    const answer = browser.$(approval).$('button[aria-label="Run once"]')
    await answer.waitForDisplayed()
    await answer.waitForEnabled()
    await activeDeltas(
      app,
      started.map(({ threadId }) => threadId)
    )
    await stillHeld()
    await answer.click()
    await until(async () => !(await browser.$(approval).isExisting()), 'Bravo displays its approval as resolved')
    await stillHeld()

    // The external peer sends a real JSON-RPC refusal to this specific UI steer.
    await app.gate('steer-refuse')
    await submitWhileWorking(browser, steerText, steerKeys)
    await until(async () => {
      const receipt = browser.$(rejected)
      return (await receipt.isDisplayed()) && (await receipt.getText()).includes(errorText)
    }, 'Bravo shows the actual provider refusal')
    let state = await ready(browser, bravo)
    onlyOwner(state, queueText, false, bravo.name)
    onlyOwner(state, steerText, true, bravo.name)
    onlyOwner(state, errorText, true, bravo.name)

    await select(browser, charlie)
    await browser.$(approval).waitForDisplayed()
    state = await ready(browser, charlie)
    onlyOwner(state, queueText, false, charlie.name)
    onlyOwner(state, steerText, false, charlie.name)
    onlyOwner(state, errorText, false, charlie.name)

    await select(browser, alpha)
    await browser.$(approval).waitForDisplayed()
    state = await ready(browser, alpha)
    onlyOwner(state, queueText, true, alpha.name)
    onlyOwner(state, steerText, false, alpha.name)
    onlyOwner(state, errorText, false, alpha.name)
    await activeDeltas(
      app,
      started.map(({ threadId }) => threadId)
    )
    await stillHeld()
    await browser.$(stop).waitForEnabled()
    await browser.$(stop).click()
    await ready(browser, alpha, 'interrupted')
    await until(() => browser.$('button=Resume').isEnabled(), 'Alpha retains its paused queue after Stop')
    assert.match(await browser.$(queue).getText(), /GEN-187 queued in Alpha only/)
    await stillHeld()

    // Leave Bravo selected when the retired Charlie reply reaches the renderer.
    await select(browser, bravo)
    await releaseRead(browser)
    const timing = await until(async () => {
      const read = await readTiming(browser)
      return read?.deliveredAt ? read : false
    }, 'delayed Charlie response delivered')
    app.result.historyRead = {
      ...timing,
      transportRoundTripMs: timing.hostRespondedAt - timing.sentAt,
      rendererHoldMs: timing.deliveredAt - timing.heldAt
    }
    await until(
      () => browser.execute(() => window.__BYTEBITE_CODE_HISTORY_METRICS__().pendingReads === 0),
      'released and current history reads settle'
    )
    state = await ready(browser, bravo)
    onlyOwner(state, queueText, false, bravo.name)
    onlyOwner(state, errorText, true, bravo.name)
    onlyOwner(state, charlie.prompt, false, bravo.name)
    await activeDeltas(app, [bravo.threadId, charlie.threadId])

    const traffic = await app.records()
    const request = traffic.find(
      ({ direction, message }) =>
        direction === 'in' &&
        message.method === 'item/commandExecution/requestApproval' &&
        message.params.threadId === bravo.threadId
    )
    assert.ok(request, 'Bravo received a provider request')
    assert.equal(
      traffic.filter(
        ({ direction, message, pid }) =>
          direction === 'out' &&
          pid === request.pid &&
          message.id === request.message.id &&
          message.result?.decision === 'accept'
      ).length,
      1,
      'one real approval answer to Bravo’s request'
    )
    assert.deepEqual(
      traffic
        .filter(({ direction, message }) => direction === 'out' && message.method === 'turn/interrupt')
        .map(({ message }) => message.params.threadId),
      [alpha.threadId],
      'Stop reached only Alpha'
    )
    const steer = traffic.filter(({ direction, message }) => direction === 'out' && message.method === 'turn/steer')
    assert.equal(steer.length, 1)
    assert.equal(steer[0].message.params.threadId, bravo.threadId)
    assert.ok(
      traffic.some(
        ({ direction, message, pid }) =>
          direction === 'in' &&
          pid === steer[0].pid &&
          message.id === steer[0].message.id &&
          message.error?.message === errorText
      ),
      'the refusal came from the real provider RPC'
    )
    assert.equal(
      traffic.filter(({ direction, message }) => direction === 'out' && message.method === 'turn/start').length,
      3
    )
    app.result.assertions.push(
      'Three live provider streams overlap a held real history response across Answer and Stop.',
      'Queue and the real Codex refusal appear only in their owning Sessions.',
      'The late Charlie page leaves Bravo selected.'
    )
  } finally {
    await releaseRead(browser)
    await app.gate('continue')
  }
}
