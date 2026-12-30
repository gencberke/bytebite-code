// Two live Sessions, one Stop. The embedded driver drags A beside B, while
// GPUI uses Split. Setup is outside the measured two-stream interval.
import assert from 'node:assert/strict'
import { readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { jsonLines, until } from '../native/codex-app.mjs'
import { composerReady } from '../native/measurement-page.mjs'

const prefix = 'Codex peer is working.'
const prompts = ['Continue stream A', 'Interrupt stream B']
// Both streams advance throughout the scored four seconds. B then waits for
// Stop at a fixed byte boundary while A continues. A wall-clock click can
// race an extra fragment on either driver.
const streams = [60, 32].map((fragments, i) => ({
  reply: Array.from({ length: fragments }, (_, n) => ' ' + 'AB'[i] + String(n).padStart(2, '0')).join(''),
  fragments,
  perTick: 1,
  intervalMs: 160
}))
export const paneRoute = { name: 'panes', prompts, streams, togetherMs: 4000, continuedMs: 2000 }
const pause = (ms) => ({ op: 'sleep', ms })
const wait = (state) => ({ op: 'wait', state })
const mark = (name) => ({ op: 'mark', name })
const signal = (name) => ({ op: 'await_signal', name })
const send = (i) => [
  { op: 'text', text: prompts[i] },
  { op: 'key', key: 'enter' },
  wait({ sessions: 201 + i, status: 'working', reply_bytes: prefix.length, draft_bytes: 0 })
]
export const paneSteps = [
  wait({ online: true, sessions: 200, sidebar: true, session: false, editor: true }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850 }),
  pause(5000),
  mark('idle'),
  pause(5000),
  mark('setup'),
  ...send(0),
  signal('second-ready'),
  { op: 'action', action: 'new_tab' },
  wait({ session: false, editor: true, draft_bytes: 0 }),
  ...send(1),
  { op: 'action', action: 'split' },
  wait({ panes: 2, status: 'working' }),
  pause(750),
  mark('paired'),
  signal('streams-running'),
  pause(750),
  mark('together'),
  pause(paneRoute.togetherMs),
  mark('target'),
  wait({ status: 'working', reply_bytes: prefix.length + streams[1].reply.length }),
  { op: 'click_stop' },
  wait({ status: 'interrupted' }),
  pause(350),
  mark('interrupted'),
  pause(paneRoute.continuedMs),
  mark('continued'),
  signal('continue'),
  pause(2000),
  mark('settled'),
  pause(30000),
  mark('after30'),
  pause(30000),
  mark('after60'),
  pause(900)
]

export function paneMarks(marks) {
  return marks.map((m, i) => ({
    ...m,
    round: 1,
    active: m.name === 'together',
    screen: i < 3 ? 'newSession' : 'twoPanes'
  }))
}

export async function preparePanes(control) {
  await writeFile(join(control, 'measure-hold'), '')
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify(streams[0]))
}

async function prepareSecond(control) {
  // Each peer reads its spec once at turn/start and echoes the generated
  // text. Don't replace A's spec until the peer has actually consumed it.
  await until(
    async () => (await readFile(join(control, 'measure-stream-text.txt'), 'utf8')) === streams[0].reply,
    'first stream prepared'
  )
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify(streams[1]))
  await writeFile(join(control, 'second-ready'), '')
}

async function releaseStreams(control) {
  await until(
    async () => (await readFile(join(control, 'measure-stream-text.txt'), 'utf8')) === streams[1].reply,
    'second stream prepared'
  )
  await rm(join(control, 'measure-hold'))
  await writeFile(join(control, 'streams-running'), '')
}

async function finishRemaining(control) {
  await until(
    async () =>
      (await jsonLines(join(control, 'peer.jsonl'))).filter((e) => e.stage === 'measure-stream-emitted').length === 2,
    'remaining stream emitted'
  )
  await writeFile(join(control, 'continue'), '')
}

export async function drivePaneGates(root) {
  const control = join(root, 'control')
  const reached = async (name) =>
    until(
      async () =>
        (await jsonLines(join(root, 'evidence', 'events.jsonl'))).some((e) => e.op === 'mark' && e.name === name),
      'GPUI reached ' + name,
      30000
    )
  await reached('setup')
  await prepareSecond(control)
  await reached('paired')
  await releaseStreams(control)
  // No driver-log polling while both Sessions are being sampled.
  await sleep(paneRoute.togetherMs + paneRoute.continuedMs)
  await reached('continued')
  await finishRemaining(control)
}

function pagePanes() {
  const visible = (node) => {
    if (!node || node.closest('[aria-hidden="true"], [inert]')) return false
    const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT)
    let text = walker.nextNode()
    while (text && !text.data.trim()) text = walker.nextNode()
    if (!text) return false
    for (let parent = text.parentElement; parent; parent = parent.parentElement) {
      const style = getComputedStyle(parent)
      if (style.visibility !== 'visible' || Number(style.opacity) === 0) return false
    }
    const range = document.createRange()
    range.selectNodeContents(text)
    const rect = Array.from(range.getClientRects()).at(-1)
    if (!rect?.height || !rect.width) return false
    const hit = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2)
    return node.contains(hit)
  }
  return Array.from(document.querySelectorAll('[data-session-pane]'))
    .sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left)
    .map((pane) => {
      const turns = pane.querySelectorAll('[data-turn-status]')
      if (turns.length !== 1) return null
      const turn = turns[0]
      const { sessionId, turnId, turnStatus: status } = turn.dataset
      const text = (slot) => turn.querySelector('[data-slot="' + slot + '"] [data-slot="chat-markdown"]')
      const reply = text('assistant-message')
      const line = turn.querySelector('[data-slot="turn-line"]')
      const label = { working: 'Working', interrupted: 'Interrupted', completed: 'Worked' }[status]
      return {
        sessionId,
        turnId,
        status,
        active: pane.dataset.paneActive === 'true',
        prompt: text('user-message')?.textContent.trim(),
        reply: reply?.textContent.trim() ?? '',
        lineVisible: visible(line) && line.textContent.trim().startsWith(label),
        replyVisible: visible(reply)
      }
    })
}

export async function runBrowserPanes(app, checkpoint) {
  const { drag } = await import('../native/multi-session.mjs')
  const { browser, control } = app
  const observe = async (name) => checkpoint(name, { pane_rows: await browser.execute(pagePanes) })
  const submit = async (prompt) => {
    await composerReady(browser)
    const input = browser.$('textarea[aria-label="Message"]')
    assert.equal(await input.getValue(), '')
    await input.setValue(prompt)
    await browser.keys('Enter')
    await until(
      async () => (await app.latestStatus()) === 'working' && (await app.text()).trim() === prefix,
      'working reply before split'
    )
    return browser.$('[data-turn-status="working"]').getAttribute('data-session-id')
  }
  await checkpoint('setup')
  const a = await submit(prompts[0])
  await prepareSecond(control)
  await browser.$('button[aria-label="New session tab"]').click()
  await browser.$('[data-turn-status]').waitForExist({ reverse: true })
  const b = await submit(prompts[1])
  assert.ok(a && b && a !== b)
  await drag(app, '[data-session-row-id="' + a + '"] [role="button"]', '[data-slot="app-panel"] main', 0.93, 0.4)
  const left = '[data-session-pane]:has([data-session-id="' + b + '"])'
  await browser.$(left + ' textarea[aria-label="Message"]').click({ button: 'left' })
  await browser.$(left + '[data-pane-active="true"]').waitForDisplayed()
  await sleep(750)
  await observe('paired')
  await releaseStreams(control)
  await sleep(750)
  await observe('together')
  await sleep(paneRoute.togetherMs)
  await observe('target')
  await until(async () => {
    const [target] = await browser.execute(pagePanes)
    return target?.sessionId === b && target.status === 'working' && target.reply === prefix + streams[1].reply
  }, 'B finished streaming and is waiting for Stop')
  await browser.$(left + ' button[aria-label="Stop the agent"]').click({ button: 'left' })
  await browser.$(left + ' [data-turn-status="interrupted"]').waitForExist()
  await sleep(350)
  await observe('interrupted')
  await sleep(paneRoute.continuedMs)
  await observe('continued')
  await finishRemaining(control)
  await sleep(2000)
  await observe('settled')
  await sleep(30000)
  await observe('after30')
  await sleep(30000)
  await observe('after60')
  await sleep(900)
}

// The scripted peer can reuse both its PID and "native-turn". Thread ID
// and the distinct text of the prompt and reply bind each send to a pane.
export function verifyPanePeer(events) {
  const received = events.filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
  const sent = events.filter((e) => e.stage === 'sent')
  const deltas = sent.filter((e) => e.value.method === 'item/agentMessage/delta')
  const terminals = sent.filter((e) => e.value.method === 'turn/completed')
  const stops = events.filter((e) => e.stage === 'interrupt')
  assert.equal(received.length, 2)
  assert.equal(events.filter((e) => e.stage === 'turn-started').length, 2)
  const emitted = events.filter((e) => e.stage === 'measure-stream-emitted')
  assert.deepEqual(
    emitted.map((e) => e.value.bytes),
    [streams[1].reply.length, streams[0].reply.length]
  )
  assert.deepEqual(
    events.filter((e) => e.stage === 'terminal').map((e) => e.value),
    ['interrupted', 'completed']
  )
  assert.equal(new Set(received.map((e) => e.value.params.threadId)).size, 2)
  assert.equal(stops.length, 1, 'one targeted Stop')
  assert.ok(
    events.indexOf(emitted[0]) < events.indexOf(stops[0]) && events.indexOf(stops[0]) < events.indexOf(emitted[1]),
    'Stop must fall between the two emission boundaries'
  )
  assert.equal(terminals.length, 2)
  assert.ok(deltas.every((e) => received.some((r) => r.value.params.threadId === e.value.params.threadId)))
  const turns = received.map(({ pid, value: { params } }, i) => {
    const { threadId } = params
    assert.ok(threadId)
    assert.deepEqual(
      params.input.filter((item) => item.type === 'text').map((item) => item.text),
      [prompts[i]]
    )
    const changes = deltas.filter((e) => e.value.params.threadId === threadId)
    const turnId = changes[0]?.value.params.turnId
    assert.ok(turnId && changes.every((e) => e.pid === pid && e.value.params.turnId === turnId))
    assert.ok(events.indexOf(received[i]) < events.indexOf(changes[0]))
    const fragments = changes.length - 1
    assert.equal(fragments, streams[i].fragments)
    const reply = changes.map((e) => e.value.params.delta).join('')
    assert.equal(reply, prefix + streams[i].reply.slice(0, fragments * 4))
    assert.ok(events.indexOf(changes[1]) < events.indexOf(stops[0]), 'both streams must emit before Stop')
    const terminal = terminals.find((e) => e.value.params.threadId === threadId)
    assert.equal(terminal?.pid, pid)
    assert.equal(terminal.value.params.turn.id, turnId)
    assert.equal(terminal.value.params.turn.status, i ? 'interrupted' : 'completed')
    assert.ok(events.indexOf(changes.at(-1)) < events.indexOf(terminal))
    if (i) {
      assert.equal(stops[0].pid, pid)
      assert.deepEqual(stops[0].value, { threadId, turnId }, 'Stop must target B')
      assert.ok(events.indexOf(stops[0]) < events.indexOf(terminal))
    }
    return { pid, prompt: prompts[i], threadId, turnId, fragments, reply }
  })
  const interrupted = terminals.find((e) => e.value.params.threadId === turns[1].threadId)
  assert.ok(
    events
      .slice(events.indexOf(interrupted) + 1)
      .some(
        (e) =>
          e.stage === 'sent' &&
          e.value.method === 'item/agentMessage/delta' &&
          e.value.params.threadId === turns[0].threadId
      ),
    'A must emit fresh text after the interrupted terminal for B'
  )
  return turns
}

export function checkPaneEvidence(record, require) {
  const expected = paneSteps.filter((s) => s.op === 'mark').map((s) => s.name)
  require(record.marks.length === expected.length &&
    record.marks.every((m, i) => m.name === expected[i]), 'missing or reordered pane markers')
  const marks = record.marks.slice(3)
  const rows = (name) => marks.find((m) => m.name === name)?.state.pane_rows
  const initial = rows('paired')
  const [b, a] = initial ?? []
  require(a?.sessionId && b?.sessionId && a.sessionId !== b.sessionId && a.turnId && b.turnId, 'missing distinct panes')
  for (const { name, state } of marks) {
    const panes = state.pane_rows
    const live = ['paired', 'together', 'target'].includes(name)
    const settled = ['settled', 'after30', 'after60'].includes(name)
    require(panes?.length === 2 &&
      panes.every((p, index) => {
        const expected = initial?.[index]
        const thread = record.turns[1 - index]
        const status = index === 0 ? (live ? 'working' : 'interrupted') : settled ? 'completed' : 'working'
        if (
          !p ||
          !expected ||
          p.active !== (index === 0) ||
          p.sessionId !== expected.sessionId ||
          p.turnId !== expected.turnId ||
          p.prompt !== thread.prompt ||
          p.status !== status
        )
          return false
        if (status === 'interrupted') return p.lineVisible === true
        if (!p.replyVisible || !p.reply?.startsWith(prefix) || !thread.reply.startsWith(p.reply)) return false
        if (name === 'paired') return p.reply === prefix
        if (settled) return p.lineVisible && p.reply === thread.reply
        return p.reply.startsWith(prefix + (index === 0 ? ' B00' : ' A00'))
      }), 'missing or wrong visible pane result at ' + name)
  }
  const length = (name, index) => rows(name)?.[index]?.reply?.length
  require([0, 1].every((i) => length('target', i) > length('together', i)), 'both visible replies must grow')
  require(length('interrupted', 1) >= length('target', 1) &&
    length('continued', 1) > length('interrupted', 1), 'A did not visibly progress after B stopped')
  const samples = record.samples.filter(
    (s) => s.at >= marks.find((m) => m.name === 'together')?.at && s.at < marks.find((m) => m.name === 'target')?.at
  )
  require(samples.length &&
    samples.every((s) =>
      record.turns.every((t) => s.rows.some((r) => r.role === 'provider' && r.pid === t.pid))
    ), 'missing concurrent provider coverage')
}
