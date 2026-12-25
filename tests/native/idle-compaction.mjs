import assert from 'node:assert/strict'
import { rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { ClaudeApp } from './claude-app.mjs'
import { until } from './codex-app.mjs'
import { slashRows } from './slash-menu.mjs'

// GEN-73 CP6 on the assembled app, through the scripted Claude peer's `compact` scenario: every
// ordinary reply reports 241,240 tokens of context (over the 200,000-token floor), `/compact`
// compacts with Claude's own frames, and `hold-compaction` keeps a compaction running until
// `release-compaction` or an interrupt. A Session goes stale the way the engine suite makes it
// (its latest Turn settled long ago): with the app quit, the latest Turn's saved settle time is
// moved back 71 minutes in the case's own store, past the 70-minute stale time; the relaunch then
// reads it as any restart does. Only the peer is scripted.

const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`
const STALE_MS = 71 * 60_000

export class CompactionApp extends ClaudeApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id, 'compact')
  }
  async open() {
    await super.open()
    // The scripted Claude ends an interrupted Turn at once, as the real CLI does.
    await writeFile(join(this.control, 'terminal'), 'release\n')
  }
}

/** The text of every user message the app wrote to Claude, in order. */
async function sentTexts(app) {
  return (await app.records())
    .filter((r) => r.direction === 'out' && r.message?.type === 'user')
    .map(({ message }) => {
      const content = message.message?.content
      return typeof content === 'string' ? content : (content ?? []).map((block) => block.text ?? '').join('')
    })
}

const notices = (app) =>
  app.browser.execute(() =>
    [...document.querySelectorAll('[data-slot="compaction-notice"]')].map((notice) => ({
      state: notice.dataset.state,
      text: notice.textContent.trim()
    }))
  )
const lastTurnStatus = (app) =>
  app.browser.execute(() => [...document.querySelectorAll('[data-turn-status]')].at(-1)?.dataset.turnStatus)
const queueTray = (app) => app.browser.$('[data-slot="queued-messages"]')
const rowState = (app, id) => app.browser.$(`[data-session-row-id="${id}"]`).getAttribute('data-session-state')

/** Waits until the conversation shows `count` notices, the last one in `state`, and returns them. */
async function noticeIn(app, count, state, text) {
  return until(
    async () => {
      const shown = await notices(app)
      return shown.length === count && shown.at(-1).state === state && (!text || text.test(shown.at(-1).text)) && shown
    },
    `compaction notice ${count} ${state}`,
    30000
  )
}

/** Types and sends `text`; the emptied box shows the engine took it. */
async function submit(app, text) {
  const field = app.browser.$('textarea[aria-label="Message"]')
  await field.setValue(text)
  await until(async () => (await field.getValue()) === text, 'the message is typed')
  const send = app.browser.$('button[aria-label="Send"]')
  await send.waitForEnabled()
  await send.click()
  await until(async () => (await field.getValue()) === '', `"${text}" was sent`)
}

const userMessages = (app) =>
  app.browser.execute(() =>
    [...document.querySelectorAll('[data-slot="user-message"]')].map((message) => message.textContent)
  )

/** The Turn `text` started has completed and nothing waits in the queue. */
async function settledReply(app, text) {
  await until(
    async () =>
      (await userMessages(app)).some((message) => message.includes(text)) &&
      (await lastTurnStatus(app)) === 'completed' &&
      !(await queueTray(app).isExisting()),
    `the Turn for "${text}" completed`,
    30000
  )
}

/** The Session goes stale: its latest Turn settled 71 minutes earlier, written while the app is closed. */
function makeStale(app, sessionId) {
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
  try {
    const row = db
      .prepare('SELECT id, header FROM paging_turns WHERE session_id = ? ORDER BY position DESC LIMIT 1')
      .get(sessionId)
    const header = JSON.parse(row.header)
    assert.equal(typeof header.settledAtMs, 'number', 'the latest Turn has settled')
    assert.ok(header.progress?.context?.usedTokens >= 200000, 'and reported context over the floor')
    header.settledAtMs -= STALE_MS
    db.prepare('UPDATE paging_turns SET header = ? WHERE id = ?').run(JSON.stringify(header), row.id)
    return { turn: row.id, context: header.progress.context.usedTokens }
  } finally {
    db.close()
  }
}

async function generalSettings(app) {
  const { browser } = app
  if (!(await browser.$('[data-slot="settings-page"]').isExisting()))
    await browser.$('button[aria-label="Settings"]').click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Sessions').click()
  const select = browser.$('select[aria-label="Compact idle sessions"]')
  await select.waitForDisplayed({ timeout: 15000 })
  await browser.execute(() =>
    document.querySelector('section[aria-label="Sessions"]')?.scrollIntoView({ block: 'center' })
  )
  return select
}

const savedSetting = async (app) => {
  const [snapshot] = await app.browser.execute(async () => [await window.__TAURI_INTERNALS__.invoke('read_settings')])
  return snapshot.settings.find((setting) => setting.key === 'general.idleCompaction')?.value ?? null
}

async function chooseSetting(app, value) {
  await app.browser.execute((value) => {
    const select = document.querySelector('select[aria-label="Compact idle sessions"]')
    // Drive the shared NativeSelect's change event in WebKit; the macOS select popup is external.
    select.value = value
    select.dispatchEvent(new Event('change', { bubbles: true }))
  }, value)
  await until(async () => (await savedSetting(app)) === value, `Compact idle sessions saved as ${value}`)
}

/** Reopens the app on the Session after `makeStale`, ready to send. */
async function relaunchStale(app, id, frame) {
  await app.close()
  const stale = makeStale(app, id)
  await app.open()
  await frame()
  await app.selectSession(id, { expand: false })
  await until(
    async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'composer ready after the relaunch',
    45000
  )
  return stale
}

export async function compactionStates(app, { shot, frame }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app

  // Settings → Sessions: the row, its default and every choice, saved through the engine.
  const select = await generalSettings(app)
  observed.settingDefault = await select.getValue()
  observed.settingOptions = await browser.execute(() =>
    [...document.querySelector('select[aria-label="Compact idle sessions"]').options].map((option) => option.text)
  )
  assert.equal(observed.settingDefault, 'beforeCacheExpires', "While you're away by default")
  assert.deepEqual(observed.settingOptions, ["While you're away", 'When you return', 'Never'])
  await shot(app, 'compaction-setting-away')
  await chooseSetting(app, 'off')
  await shot(app, 'compaction-setting-never')
  await chooseSetting(app, 'onReturn')
  await shot(app, 'compaction-setting-return')
  await chooseSetting(app, 'beforeCacheExpires')
  await browser.$('button[aria-label="Close settings"]').click()

  await app.setup()
  await submit(app, 'Remember the word harbor.')
  await settledReply(app, 'Remember the word harbor.')
  const id = await browser.$('[data-session-id]').getAttribute('data-session-id')
  observed.session = id

  // `/compact` from the slash menu: a manual compaction Turn, held so its running line shows.
  await app.gate('hold-compaction')
  observed.slashRows = await slashRows(app, '/compact', '/compact')
  await browser.keys('Enter')
  await until(
    async () => (await browser.$('textarea[aria-label="Message"]').getValue()) === '/compact ',
    'the menu put /compact in the box'
  )
  await browser.$('button[aria-label="Send"]').click()
  observed.manualRunning = await noticeIn(app, 1, 'running', /^Compacting context$/)
  await until(async () => (await lastTurnStatus(app)) === 'working', 'the manual compaction Turn works')
  await shot(app, 'compaction-manual-running')
  await app.gate('release-compaction')
  observed.manualCompleted = await noticeIn(app, 1, 'completed', /^Context compacted · 29,516 → 9,196 tokens$/)
  await until(async () => (await lastTurnStatus(app)) === 'completed', 'the manual compaction Turn completed')
  await shot(app, 'compaction-manual-completed')
  await rm(join(app.control, 'release-compaction'))

  // A compaction Turn never compacts again by itself; an ordinary reply goes over the floor again.
  await submit(app, 'Note the second word: lantern.')
  await settledReply(app, 'Note the second word: lantern.')

  // Stale and over the floor: the message waits in the queue tray while the compaction runs.
  observed.firstStale = await relaunchStale(app, id, frame)
  const first = 'What was the first word?'
  await submit(app, first)
  observed.returnRunning = await noticeIn(app, 2, 'running', /^Compacting context before sending · \d/)
  await queueTray(app).waitForDisplayed({ timeout: 15000 })
  observed.queueRow = await queueTray(app).getText()
  assert.match(observed.queueRow, new RegExp(first), 'the message waits in the queue tray')
  // Nothing the queue offers stops a compaction: the message just waits (the owner, 2026-12-08).
  assert.equal(await queueTray(app).$('button=Steer').isExisting(), false, 'the waiting message offers no Steer')
  observed.rowWhileCompacting = await rowState(app, id)
  assert.notEqual(observed.rowWhileCompacting, 'working', 'an automatic compaction does not show as working')
  await shot(app, 'compaction-return-running')
  await app.gate('release-compaction')
  observed.returnCompleted = await noticeIn(
    app,
    2,
    'completed',
    /^Context compacted before sending · 29,516 → 9,196 tokens$/
  )
  await settledReply(app, first)
  const sent = await sentTexts(app)
  observed.sentAfterReturn = sent
  assert.deepEqual(sent.slice(-2), ['/compact', first], 'the compaction ran first, then the message')
  await shot(app, 'compaction-return-completed')
  await rm(join(app.control, 'release-compaction'))
}

const pending = ['Pending fixture', 'Test app']
const compactionPairs = [
  ['compaction-setting-away', 'sessionsGroup', 'settings/compaction-setting', 'compactIdleSessions', pending],
  ['compaction-setting-return', 'sessionsGroup', 'settings/compaction-setting', 'compactIdleSessionsOnReturn', pending],
  ['compaction-setting-never', 'sessionsGroup', 'settings/compaction-setting', 'compactIdleSessionsNever', pending],
  ['compaction-manual-running', 'timeline', 'session-timeline/compaction-notice', 'noticeA', pending, 'root'],
  ['compaction-manual-completed', 'timeline', 'session-timeline/compaction-notice', 'noticeA', pending, 'root'],
  ['compaction-return-running', 'timeline', 'session-timeline/compaction-notice', 'noticeA', pending, 'root'],
  ['compaction-return-running', 'attachmentQueue', 'composer/composer', 'workingQueueWithoutSteer', pending],
  ['compaction-return-completed', 'timeline', 'session-timeline/compaction-notice', 'noticeA', pending, 'root']
]
export const compactionComparison = {
  fixtures: [...new Map(compactionPairs.map(([, , file, state]) => [`${file}:${state}`, [file, state]])).values()],
  pairs: compactionPairs.map(([app, region, file, state, labels, designRegion = region]) => ({
    id: `${app}-${state}`,
    design: [shotName(file, state), designRegion],
    app: [app, region],
    labels
  }))
}
