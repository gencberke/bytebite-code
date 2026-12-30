// Optional foreground function in reference.mjs. The same staged, scripted
// host and private workspace survive a complete host shutdown and relaunch.
import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { mkdir, readFile, readdir, realpath, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { hostPid } from '../native/app-quit.mjs'
import { jsonLines, until } from '../native/codex-app.mjs'
import { composerReady } from '../native/measurement-page.mjs'
import { RECONNECT_STREAM } from '../native/measurement-streaming.mjs'
import { question } from './screens.mjs'

export { RECONNECT_STREAM }
export const modes = ['retry', 'retry-stored', 'quota-send', 'reconnect']
const suffix = ' keep this unsent note'
const field = (app) => app.browser.$('textarea[aria-label="Message"]')
const compact = (text) => text.replace(/\s+/g, '')
const draftKey = 'sphyrna.composerDraft.v2:["draft","new"]'
const pendingKey = 'sphyrna.composerPending.v1:["draft","new"]'

export async function prepareRecovery(app, mode) {
  assert.ok(modes.includes(mode) && !app.live && !app.executable && !app.discoveryRoot)
  const measure = join(app.output, 'recovery-measure')
  await mkdir(measure)
  app.environment.BYTEBITE_CODE_MEASURE_DIR = measure
  await writeFile(join(app.control, 'measure-hold'), '', { flag: 'wx' })
}

async function snapshot(app) {
  return app.browser.execute(
    (draftKey, pendingKey) => {
      const messages = document.querySelectorAll('textarea[aria-label="Message"]')
      const turns = document.querySelectorAll('[data-turn-status]')
      const t = turns[0]?.dataset
      const text = messages.length === 1 ? messages[0].value : undefined
      const key = t ? 'sphyrna.composerDraft.v2:' + JSON.stringify(['session', t.sessionId]) : draftKey
      return {
        text,
        stored: localStorage.getItem(key),
        pending: localStorage.getItem(pendingKey) !== null,
        turns: turns.length,
        session: t?.sessionId,
        turn: t?.turnId,
        status: t?.turnStatus,
        rows: document.querySelectorAll('[data-session-row-id]').length,
        refused: document.body.innerText.includes('Message not sent. Make room for the delivery record')
      }
    },
    draftKey,
    pendingKey
  )
}

// Before applying quota pressure, prove the acceptance WebView saved our fresh
// composer marker inside the disposable profile. Never follow links, read an
// installed browser directory or return database contents as evidence.
async function privateMarker(root, marker) {
  const canonical = await realpath(root)
  assert.equal(canonical, root)
  let visited = 0
  let bytes = 0
  async function find(dir, depth) {
    if (depth > 14) return false
    for (const entry of await readdir(dir, { withFileTypes: true })) {
      assert.ok(++visited <= 4096, 'unexpected profile size')
      const file = join(dir, entry.name)
      if (entry.isSymbolicLink()) continue
      if (entry.isDirectory()) {
        if (await find(file, depth + 1)) return true
      } else if (
        entry.isFile() &&
        (/(?:\.localstorage|^localstorage\.sqlite3)(?:-wal)?$/i.test(entry.name) ||
          (/[\\/]Local Storage[\\/]leveldb$/i.test(dir) && /\.(log|ldb)$/.test(entry.name)))
      ) {
        const info = await stat(file)
        bytes += info.size
        assert.ok(info.nlink === 1 && bytes <= 32 * 1024 * 1024)
        const data = await readFile(file)
        if (data.includes(marker) || data.includes(Buffer.from(marker, 'utf16le'))) return true
      }
    }
    return false
  }
  assert.ok(await find(root, 0), 'cannot prove private WebView storage, quota case unavailable')
}

async function restart(app, note, prove) {
  await app.close()
  await app.gone({ required: true })
  if (prove) await prove()
  await app.open()
  await composerReady(app.browser)
  await note('reopened')
}

async function storageCase(app, mode, home, note) {
  // The reference runner already pins the WebView2 location. On macOS
  // also require an actual WebKit container inside the private home.
  const profile = process.platform === 'win32' ? join(home, 'webview2') : join(home, 'Library', 'WebKit')
  assert.equal(await realpath(profile), profile)
  assert.ok((await readdir(profile)).length, 'empty private browser container')
  const marker = 'private-' + randomUUID()
  await field(app).setValue(marker)
  assert.equal((await snapshot(app)).stored, marker)
  await restart(app, note, () => privateMarker(profile, marker))
  assert.equal((await snapshot(app)).text, marker)
  await field(app).setValue(question)
  const initial = await note('before-quota', { privateMarkerConfirmed: true })
  assert.deepEqual([initial.stored, initial.text, initial.pending, initial.rows], [question, question, false, 0])
  const pad = 'gen410-quota-' + randomUUID()
  assert.equal(await app.browser.execute((key) => localStorage.getItem(key), pad), null)
  try {
    const pressure = await app.browser.execute((key) => {
      // Grow one disposable value, then find the last character that fits.
      // Stop without attempting the edit if the host has a larger allowance.
      let n = 0
      let refused = false
      const cap = 6 * 1024 * 1024
      for (let size = 1024 * 1024; size >= 1; size /= 2) {
        while (n + size <= cap) {
          try {
            localStorage.setItem(key, 'q'.repeat(n + size))
            n += size
          } catch (error) {
            if (error.name !== 'QuotaExceededError') throw error
            refused = size === 1
            break
          }
        }
      }
      return { n, refused }
    }, pad)
    await note('quota', pressure)
    assert.ok(pressure.n > 0 && pressure.refused, 'bounded quota probe did not reach an actual failure')
    await field(app).addValue(suffix)
    const blocked = await note('unsaved')
    assert.deepEqual(
      [blocked.text, blocked.stored, blocked.pending, blocked.rows],
      [question + suffix, question, false, 0]
    )
    if (mode === 'quota-send') {
      // A comparison against native refusal. An actual dispatch is a failed
      // parity check even though the provider is the disposable scripted peer.
      await field(app).click()
      await app.browser.keys('Enter')
      await until(async () => {
        const s = await snapshot(app)
        return s.refused || s.turns || (await starts(app)).length
      }, 'visible refusal or observed dispatch')
      const result = await note('after-enter')
      if (result.turns || !result.refused) {
        // A working Turn can appear before turn/start crosses the process
        // boundary. Let the scripted peer acknowledge it before cleanup.
        await until(
          async () =>
            (await jsonLines(join(app.control, 'peer.jsonl'))).some(
              (e) => e.stage === 'received' && e.value.method === 'turn/start'
            ),
          'scripted peer received the unexpected send'
        )
        await note('peer-received')
      }
      assert.ok(
        result.refused && !result.turns && !result.rows && result.text === question + suffix,
        'beta did not refuse a plain local send with storage full'
      )
    }
  } finally {
    await app.browser.execute((key) => localStorage.removeItem(key), pad)
  }
  await field(app).addValue('!')
  const saved = await note('retried')
  const expected = question + suffix + '!'
  assert.deepEqual([saved.text, saved.stored, saved.pending, saved.rows], [expected, expected, false, 0])
  if (mode === 'retry-stored') {
    // Separate an immediate quit from a retry whose bytes reached the private
    // backing file. The file may be a WAL. Reopening still has to prove the edit.
    await until(
      async () => {
        await privateMarker(profile, expected)
        return true
      },
      'retried text in disposable browser storage',
      5000
    )
    await note('retry-bytes-seen')
  }
  await restart(app, note)
  const after = await note('durable')
  assert.deepEqual([after.text, after.stored, after.pending, after.rows], [expected, expected, false, 0])
}

const starts = async (app) =>
  (await app.records()).filter((e) => e.direction === 'out' && e.message.method === 'turn/start')
const connections = async (app) =>
  (await jsonLines(join(app.environment.BYTEBITE_CODE_MEASURE_DIR, 'events.jsonl'))).filter(
    (e) => e.event === 'renderer.connected'
  )
const resyncs = (app) => jsonLines(join(app.control, 'renderer-resync.jsonl'))

async function reconnect(app, note) {
  const draft = 'Edit while the receiver is paused'
  const pause = join(app.control, 'pause-renderer-events')
  const held = join(app.control, 'measure-hold')
  const { browser } = app
  await app.send(question)
  await until(async () => (await app.state()) === 'working' && (await field(app).getValue()) === '', 'working turn')
  const before = await note('working')
  assert.ok(before.turns === 1 && before.turn && before.session)
  await until(async () => (await connections(app)).length, 'initial renderer connection')
  assert.equal((await resyncs(app)).length, 0)
  const source = await until(async () => {
    const bytes = await readFile(join(app.control, 'measure-stream-text.txt'))
    return bytes.length === RECONNECT_STREAM.totalBytes && bytes.toString('utf8')
  }, 'scripted reply source')
  const expected = compact('Codex peer is working.' + source)
  const exact = () =>
    browser.execute((expected) => {
      const texts = document.querySelectorAll('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
      return texts.length === 1 && texts[0].textContent.replace(/\s+/g, '') === expected
    }, expected)
  let count
  await writeFile(pause, 'pause', { flag: 'wx' })
  try {
    await rm(held)
    await until(
      async () => (await readFile(join(app.control, 'renderer-paused'), 'utf8')).includes('paused'),
      'actual receiver paused'
    )
    await field(app).setValue(draft)
    await until(
      async () =>
        (await jsonLines(join(app.control, 'peer.jsonl'))).some(
          (e) => e.stage === 'measure-stream-emitted' && e.value.bytes === RECONNECT_STREAM.totalBytes
        ),
      'full scripted burst emitted',
      60000
    )
    const editing = await note('paused')
    assert.deepEqual([editing.text, editing.stored, editing.session], [draft, draft, before.session])
    assert.equal(await exact(), false, 'no observed lag')
    count = (await connections(app)).length
    await note('before-release', { connections: count })
  } finally {
    await rm(pause, { force: true })
  }
  await until(
    async () =>
      (await resyncs(app)).some((e) => e.kind === 'resyncRequired' && e.dropped > 0) &&
      (await connections(app)).length > count &&
      (await exact()),
    'new subscription and complete working reply',
    60000
  )
  for (const status of ['working', 'completed']) {
    if (status === 'completed') {
      await app.gate('continue')
      await until(async () => (await app.state()) === status && (await exact()), 'terminal reply', 60000)
    }
    const s = await note('recovered-' + status)
    assert.deepEqual(
      [s.session, s.turn, s.status, s.text, s.stored, s.turns, s.rows],
      [before.session, before.turn, status, draft, draft, 1, 1]
    )
  }
  await restart(app, note)
  await app.selectSession(before.session, { expand: false })
  await until(async () => (await snapshot(app)).text === draft, 'same Session draft after relaunch')
  const restored = await note('session-restored')
  assert.deepEqual(
    [restored.session, restored.turn, restored.status, restored.stored, restored.turns],
    [before.session, before.turn, 'completed', draft, 1]
  )
}

export async function runRecovery(app, mode, home, save) {
  const evidence = { mode, events: [], passed: false }
  const note = async (name, detail) => {
    const state = await snapshot(app)
    evidence.events.push({ name, at: Date.now(), host: await hostPid(app.control), state, detail })
    await save('recovery', evidence)
    return state
  }
  try {
    await composerReady(app.browser)
    const first = await snapshot(app)
    assert.ok(
      first.stored === null && first.text === '' && !first.pending && first.rows === 0 && first.turns === 0,
      'expected an empty private acceptance workspace'
    )
    await note('new-session')
    if (mode === 'reconnect') await reconnect(app, note)
    else await storageCase(app, mode, home, note)
    await app.close()
    const requests = await starts(app)
    const peer = await jsonLines(join(app.control, 'peer.jsonl'))
    const received = peer.filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
    assert.equal(received.length, requests.length, 'host and peer disagree on send count')
    assert.equal(
      new Set(evidence.events.map((e) => e.host)).size,
      mode === 'reconnect' ? 2 : 3,
      'missing fresh host after Quit'
    )
    assert.equal(requests.length, mode === 'reconnect' ? 1 : 0, 'unexpected provider dispatch count')
    if (requests.length)
      assert.deepEqual(
        requests[0].message.params.input.filter((i) => i.type === 'text').map((i) => i.text),
        [question]
      )
    if (mode === 'reconnect') {
      const done = peer.filter((e) => e.stage === 'sent' && e.value.method === 'turn/completed')
      assert.equal(done.length, 1)
      assert.equal(done[0].value.params.turn.status, 'completed')
      assert.equal(done[0].value.params.threadId, received[0].value.params.threadId)
    }
    evidence.passed = true
  } catch (error) {
    evidence.failure = String(error)
    throw error
  } finally {
    try {
      if (!evidence.passed && app.browser) {
        // Release only this trial's provider on unexpected dispatch or a
        // failed reconnect assertion. Do not leave the stalled receiver gated.
        await rm(join(app.control, 'pause-renderer-events'), { force: true })
        await rm(join(app.control, 'measure-hold'), { force: true })
        await app.gate('continue')
      }
      await app.close()
    } finally {
      evidence.connections = await connections(app)
      evidence.resyncs = await resyncs(app)
      evidence.calls = (await app.records()).filter((e) => e.direction === 'out').map((e) => e.message.method)
      const peer = await jsonLines(join(app.control, 'peer.jsonl'))
      evidence.received = peer
        .filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
        .map((e) => ({
          pid: e.pid,
          thread: e.value.params.threadId,
          text: e.value.params.input.filter((i) => i.type === 'text').map((i) => i.text)
        }))
      evidence.peer = peer.filter((e) => ['measure-stream-emitted', 'terminal', 'interrupt'].includes(e.stage))
      evidence.cleanup = app.result.processCleanup
      await save('recovery', evidence)
    }
  }
}
