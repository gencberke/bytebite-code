import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { until } from './codex-app.mjs'

const first = Array.from(
  { length: 90 },
  (_, i) => `History paragraph ${i}: recover the complete saved message 🙂.`
).join('\n\n')
const recent = ['Retry second message', 'Retry third message', 'Retry fourth message']
const turnCount = async (app) => (await app.browser.$$('[data-turn-status]')).length
const bodiesReady = (app) =>
  until(async () => !(await app.browser.$$('[data-slot="history-content"]')).length, 'mounted bodies ready')

async function completed(app, prompt) {
  const before = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length
  await app.send(prompt)
  await until(
    async () => {
      const starts = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
      const rows = await app.browser.$$('[data-turn-status]')
      return starts.length === before + 1 && (await rows.at(-1).getAttribute('data-turn-status')) === 'completed'
    },
    'completed Turn',
    45000
  )
}

async function reopen(app, id) {
  await app.newSession()
  await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
  await until(async () => (await turnCount(app)) === 3, 'latest three Turns')
  await bodiesReady(app)
  for (const prompt of recent)
    assert.ok((await app.browser.$('[data-slot="history-scroll"]').getText()).includes(prompt))
}

// Delay a real request before forwarding it; do not change IPC arguments/results.
export async function gateRead(app, command) {
  assert.equal(
    await app.browser.execute((command) => {
      const original = window.fetch
      const target = window.__TAURI_INTERNALS__.convertFileSrc(command, 'ipc')
      let release
      const gate = new Promise((resolve) => {
        release = resolve
      })
      const state = { original, release, released: false, held: 0, calls: 0 }
      window.__historyReadRetry = state
      const wrapper = async function (...args) {
        if (String(args[0]) === target) {
          state.calls++
          if (!state.released) {
            state.held++
            await gate
          }
        }
        return original.apply(this, args)
      }
      window.fetch = wrapper
      return window.fetch === wrapper
    }, command),
    true
  )
}

export const releaseRead = (app) =>
  app.browser.execute(() => {
    window.__historyReadRetry.released = true
    window.__historyReadRetry.release()
  })
export const clearRead = (app) =>
  app.browser.execute(() => {
    const state = window.__historyReadRetry
    state.release()
    window.fetch = state.original
    delete window.__historyReadRetry
  })

async function point(app, scrollTop) {
  return app.browser.execute((scrollTop) => {
    const scroller = document.querySelector('[data-slot="history-scroll"]')
    if (scrollTop !== null) scroller.scrollTop = scrollTop
    const top = scroller.getBoundingClientRect().top
    const item = [...scroller.querySelectorAll('[data-item-id]')].find(
      (row) => row.getBoundingClientRect().bottom > top
    )
    return { id: item?.dataset.itemId, offset: item ? item.getBoundingClientRect().top - top : null }
  }, scrollTop ?? null)
}

async function samePoint(app, expected) {
  const offsets = await app.browser.executeAsync((id, done) => {
    const offsets = []
    const sample = () => {
      const scroller = document.querySelector('[data-slot="history-scroll"]')
      const row = [...scroller.querySelectorAll('[data-item-id]')].find((row) => row.dataset.itemId === id)
      offsets.push(row ? row.getBoundingClientRect().top - scroller.getBoundingClientRect().top : null)
      if (offsets.length === 8) done(offsets)
      else requestAnimationFrame(sample)
    }
    requestAnimationFrame(sample)
  }, expected.id)
  assert.ok(
    expected.id && offsets.every((value) => value !== null && Math.abs(value - expected.offset) <= 2),
    `reading point: ${JSON.stringify({ expected, offsets })}`
  )
  return { expected, offsets }
}

async function lockRead(app, command, selector, expectedTurns) {
  await gateRead(app, command)
  let db
  try {
    const before = await point(app, 0)
    await until(
      async () => (await app.browser.execute(() => window.__historyReadRetry.held)) > 0,
      'real cold request held'
    )
    db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
    db.exec('BEGIN EXCLUSIVE')
    await releaseRead(app)
    await until(
      async () =>
        (await app.browser.$(`${selector} button`).isExisting()) ||
        (await app.browser.$('[data-slot="storage-error"]').isExisting()),
      'real SQLite read failure'
    )
    const state = await app.browser.execute(
      (selector) => ({
        local: document.querySelector(selector)?.textContent,
        storage: document.querySelector('[data-slot="storage-error"]')?.textContent,
        turns: document.querySelectorAll('[data-turn-status]').length,
        calls: window.__historyReadRetry.calls,
        text: document.querySelector('[data-slot="history-scroll"]')?.textContent
      }),
      selector
    )
    app.result.readFailures ??= []
    app.result.readFailures.push({ command, before, state })
    await app.appearance(`${command}-failed`)
    assert.equal(state.storage ?? null, null, 'transient read does not poison the global store')
    assert.equal(
      await app.browser.execute(() => window.__historyReadRetry.calls),
      state.calls,
      'failure waits for explicit Retry'
    )
    assert.equal(state.turns, expectedTurns)
    assert.ok(state.local.includes('temporarily busy'), 'local diagnostic explains the retryable failure')
    assert.ok(!state.local.includes('[object Object]'))
    for (const prompt of recent) assert.ok(state.text.includes(prompt), 'validated messages survive')
    app.result.readFailures.at(-1).failedAnchor = await samePoint(app, before)
    const retry = app.browser.$(`${selector} button`)
    await retry.scrollIntoView({ block: 'center' })
    await app.appearance(`${command}-retry-visible`)
    await app.browser.setWindowSize(760, 700)
    await retry.scrollIntoView({ block: 'center' })
    assert.ok(
      await app.browser.execute((selector) => {
        const status = document.querySelector(selector)
        const button = status.querySelector('button').getBoundingClientRect()
        const viewport = document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect()
        return (
          button.left >= viewport.left &&
          button.right <= viewport.right &&
          button.top >= viewport.top &&
          button.bottom <= viewport.bottom
        )
      }, selector),
      'narrow Retry remains inside the reading viewport'
    )
    await app.appearance(`${command}-retry-narrow`)
    await app.browser.setWindowSize(1280, 640)
    await retry.scrollIntoView({ block: 'center' })
    const retryPoint = await point(app)
    await retry.click()
    await until(
      async () =>
        (await app.browser.execute(() => window.__historyReadRetry.calls)) === state.calls + 1 &&
        (await retry.isExisting()),
      'second honest failure while still locked'
    )
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    app.result.readFailures.at(-1).repeatedAnchor = await samePoint(app, retryPoint)
    db.exec('ROLLBACK')
    db.close()
    db = undefined
    await retry.click()
    await until(async () => (await turnCount(app)) === 4, 'older Turn available after Retry')
    await bodiesReady(app)
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    app.result.readFailures.at(-1).recoveredAnchor = await samePoint(app, retryPoint)
    app.result.readFailures.at(-1).finalCalls = await app.browser.execute(() => window.__historyReadRetry.calls)
    await app.appearance(`${command}-recovered`)
  } finally {
    if (db) {
      db.exec('ROLLBACK')
      db.close()
    }
    await clearRead(app)
  }
}

/** Real app/store failure and recovery; only the external provider is scripted. */
export async function historyReadRetry(app) {
  await app.setup()
  await app.gate('continue')
  for (const prompt of [first, ...recent]) await completed(app, prompt)
  const session = (await app.identity()).session
  await app.browser.setWindowSize(1280, 640)
  await app.newSession()
  await gateRead(app, 'read_session_history')
  let db
  try {
    await app.browser.$(`[data-session-row-id="${session}"] [role="button"]`).click()
    await until(
      async () => (await app.browser.execute(() => window.__historyReadRetry.held)) > 0,
      'initial history read held'
    )
    await until(
      async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'current controls ready before history'
    )
    db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
    db.exec('BEGIN EXCLUSIVE')
    await releaseRead(app)
    const retry = app.browser.$('[data-slot="history-content"] button')
    await retry.waitForDisplayed({ timeout: 15000 })
    assert.match(await app.browser.$('[data-slot="history-content"]').getText(), /temporarily busy/)
    assert.equal(await turnCount(app), 0)
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    await app.appearance('initial-history-failed')
    db.exec('ROLLBACK')
    db.close()
    db = undefined
    await retry.click()
    await until(async () => (await turnCount(app)) === 3, 'initial Retry loads the latest three Turns')
    await bodiesReady(app)
    for (const prompt of recent)
      assert.ok((await app.browser.$('[data-slot="history-scroll"]').getText()).includes(prompt))
    assert.equal((await app.identity()).session, session)
    await app.appearance('initial-history-recovered')
    app.result.assertions.push(
      'A real initial history read failure offers visible Retry and recovers in the same Session without navigation'
    )
  } finally {
    if (db) {
      db.exec('ROLLBACK')
      db.close()
    }
    await clearRead(app)
  }
  await reopen(app, session)
  await lockRead(app, 'read_history_text', '[data-slot="history-content"]', 4)
  const body = app.browser.$('[data-slot="user-message"] [data-slot="chat-markdown"]')
  const actual = await app.browser.execute(() =>
    [...document.querySelector('[data-slot="user-message"] [data-slot="chat-markdown"]').querySelectorAll(':scope > p')]
      .map((p) => p.textContent)
      .join('\n\n')
  )
  assert.equal(actual, first, 'all recovered message bytes render')
  assert.ok(await body.isExisting())
  const previous = execFileSync('/usr/bin/pbpaste')
  try {
    const copy = app.browser.$('[data-slot="user-message"] button[aria-label="Copy message"]')
    await copy.scrollIntoView({ block: 'center' })
    await copy.click()
    await until(async () => (await copy.getAttribute('aria-label')) === 'Copied', 'recovered Copy confirmation')
    assert.equal(execFileSync('/usr/bin/pbpaste', { encoding: 'utf8' }), first, 'whole recovered message copies')
  } finally {
    execFileSync('/usr/bin/pbcopy', { input: previous })
  }
  app.result.recoveredBody = {
    bytes: Buffer.byteLength(first),
    sha256: createHash('sha256').update(first).digest('hex')
  }
  await reopen(app, session)
  await lockRead(app, 'read_session_history', '[data-slot="history-edge"]', 3)
  await completed(app, 'Continue after history Retry')
  app.result.assertions.push(
    'Cold body and older page failures preserve validated messages/anchor, retry honestly while locked, recover without relaunch after the real SQLite lock is released, and allow subsequent work; recovered UTF-8 body and OS clipboard are complete.'
  )
}
