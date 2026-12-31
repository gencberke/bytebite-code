// Both clients read the same reply link and workspace document.
import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { attempts } from './measurement-counters.mjs'

const prompt = 'Acceptance flow'
const reply = 'Local chart\n\n[Report](report.html)'
const cycles = 3
const visibleMs = 4500
const hiddenMs = 5000
const rounds = Array.from({ length: cycles }, (_, i) => i + 1)
export const previewRoute = { name: 'preview', scenario: 'measure-reply', prompt, reply, cycles, visibleMs, hiddenMs }

// Wait for an inline page to become large. A reload straight into a large
// frame should not earn the same result. Neither driver clicks Collapse.
// Use only the two existing, argument-free Escape signals to the parent.
const page = `<!doctype html><meta charset="utf-8"><title>Local chart</title>
<style>body{font:18px system-ui;margin:30px;background:#18354b;color:white}
meter{width:80%;height:2em}</style>
<h2>Local preview</h2><meter min="0" max="18"></meter><output></output>
<script>
function denied(read) {
  try { read(); return false } catch (error) { return error.name === 'SecurityError' }
}
// The beta WebView exposes the handler name even to sandboxed frames.
// Never invoke it. Only signal the native host if the name is absent.
const nativeEscape = !window.webkit?.messageHandlers?.ipc
if (window === top || 'ipc' in window ||
    !denied(() => parent.document) || !denied(() => localStorage) || !denied(() => sessionStorage))
  throw Error('Page isolation unavailable')
let inline = false, started = false, tick = 0
function layout() {
  if (innerHeight > 0 && innerHeight < 600) inline = true
  if (!inline || started || innerHeight <= 600) return
  started = true
  setTimeout(() => {
    if (nativeEscape) parent.postMessage('escape', '*')
    parent.postMessage('page-preview:escape', '*')
  }, ${visibleMs})
}
addEventListener('resize', layout)
layout()
setInterval(() => {
  document.querySelector('meter').value = ++tick % 19
  document.querySelector('output').textContent = ' Sample ' + tick
}, 250)
</script>`

export async function preparePreview(control, workspace) {
  await writeFile(join(workspace, 'report.html'), page)
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify({ reply, fragments: 1, perTick: 1 }))
  await writeFile(join(control, 'continue'), '')
}

const pages = (n, expanded = false) => ({
  hosts: n,
  children: n,
  shown: n,
  ready: n,
  failed: 0,
  reading: 0,
  recovery_notes: 0,
  expanded
})
const mark = (name) => ({ op: 'mark', name })
const wait = (state) => ({ op: 'wait', state })
const pause = (ms) => ({ op: 'sleep', ms })
const unloaded = pages(0)
const card = { session: true, status: 'completed', turns: 1, pages: pages(1) }
export const previewSteps = [
  wait({ online: true, sessions: 200, sidebar: true, session: false, editor: true, pages: unloaded }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850, model_ready: true, pages: unloaded }),
  pause(5000),
  mark('idle'),
  pause(5000),
  mark('setup'),
  { op: 'text', text: prompt },
  mark('send'),
  { op: 'key', key: 'enter' },
  ...rounds.flatMap((round) => [
    ...(round === 1 ? [] : [mark('reopen'), { op: 'action', action: 'previous_tab' }]),
    { ...wait({ ...card, sessions: 201 }), timeout_ms: 35000 },
    mark('inline'),
    { op: 'click', x: 1127, y: 192 },
    wait({ pages: pages(1, true) }),
    mark('expanded'),
    pause(visibleMs - 750),
    wait(card),
    mark('collapsed'),
    // Escape arrives from the child asynchronously. Route the shortcut only
    // after focus returns to the original reply control.
    wait({ ...card, reply_expand_focused: true }),
    { op: 'action', action: round === 1 ? 'new_tab' : 'next_tab' },
    wait({ session: false, tabs: 2, pages: unloaded }),
    mark('hidden'),
    pause(hiddenMs),
    mark('quiet')
  ]),
  pause(30000 - hiddenMs),
  mark('after30'),
  pause(30000),
  mark('after60'),
  pause(900)
]

// Read the actual beta shell. Do not navigate to a fixture, read across the
// sandbox, or modify the link/iframe. The sandbox origin cannot access us.
export function readFrame() {
  const frames = document.querySelectorAll('iframe')
  const frame = document.querySelector('dialog[aria-label="report.html"] iframe')
  const rect = frame?.getBoundingClientRect()
  const visible =
    !!rect?.width &&
    !!rect.height &&
    getComputedStyle(frame).opacity === '1' &&
    document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2) === frame
  return {
    count: frames.length,
    tab: document.querySelector('[data-tab-id][data-current]')?.dataset.tabId,
    live:
      visible &&
      frame.getAttribute('sandbox') === 'allow-scripts' &&
      frame.referrerPolicy === 'no-referrer' &&
      frame.src.startsWith('page-preview://localhost/'),
    expanded: !!frame?.closest('dialog[open]')
  }
}

export async function runBrowserPreview(app, checkpoint) {
  const { browser } = app
  const snapshot = () => browser.execute(readFrame)
  const observe = checkpoint
  const expectCard = async (expanded) =>
    browser.waitUntil(
      async () => {
        const frame = await snapshot()
        return frame.count === 1 && frame.live && frame.expanded === expanded
      },
      { timeout: 35000, interval: 150, timeoutMsg: 'expected live report, expanded=' + expanded }
    )
  await observe('setup')
  const input = browser.$('textarea[aria-label="Message"]')
  assert.equal(await input.getValue(), '')
  await input.setValue(prompt)
  await observe('send')
  await browser.keys('Enter')
  await browser.$('[data-turn-status="completed"]').waitForExist({ timeout: 15000 })
  const id = await browser.$('[data-turn-status="completed"]').getAttribute('data-session-id')
  assert.ok(id)
  for (const round of rounds) {
    if (round > 1) {
      await observe('reopen')
      await browser.$('[data-tab-handle="' + id + '"]').click()
    }
    await expectCard(false)
    await sleep(1000) // Match GPUI's one-second responsive-page guard.
    await observe('inline')
    await browser.$('[aria-label="Expand report.html"]').click()
    await expectCard(true)
    await observe('expanded')
    await sleep(visibleMs - 750)
    await expectCard(false)
    await observe('collapsed')
    await browser.$(round === 1 ? 'button[aria-label="New session tab"]' : '[data-tab-handle="#new-session"]').click()
    await browser.$('[data-tab-id="#new-session"][data-current="true"]').waitForExist()
    await browser.$('iframe').waitForExist({ reverse: true })
    await observe('hidden')
    await sleep(hiddenMs)
    await observe('quiet')
  }
  await sleep(30000 - hiddenMs)
  await observe('after30')
  await sleep(30000)
  await observe('after60')
  await sleep(900)
}

export function previewMarks(marks) {
  let round = 0
  return marks.map((m) => {
    if (m.name === 'inline') round++
    const active = m.name === 'expanded'
    const onPage = ['inline', 'expanded', 'collapsed'].includes(m.name)
    return { ...m, round, active, screen: onPage ? 'linkedPage' : 'newSession' }
  })
}

export function verifyPreviewPeer(events) {
  const starts = events.filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
  assert.equal(starts.length, 1)
  const {
    pid,
    value: { params }
  } = starts[0]
  assert.deepEqual(
    params.input.filter((i) => i.type === 'text').map((i) => i.text),
    [prompt]
  )
  const work = events.filter((e) =>
    ['turn-started', 'interrupt', 'measure-stream-emitted', 'terminal'].includes(e.stage)
  )
  assert.deepEqual(
    work.map((e) => e.stage),
    ['turn-started', 'measure-stream-emitted', 'terminal']
  )
  assert.ok(work.every((e) => e.pid === pid))
  assert.equal(work[1].value.bytes, Buffer.byteLength(reply))
  assert.equal(work[2].value, 'completed')
  const sent = (method) => events.filter((e) => e.stage === 'sent' && e.value.method === method)
  const deltas = sent('item/agentMessage/delta')
  const completions = sent('turn/completed')
  assert.equal(deltas.length, 1)
  assert.equal(completions.length, 1)
  const { threadId, turnId, delta } = deltas[0].value.params
  assert.ok(threadId && turnId && threadId === params.threadId)
  assert.equal(delta, reply)
  const end = completions[0].value.params
  assert.deepEqual([end.threadId, end.turn.id, end.turn.status], [threadId, turnId, 'completed'])
  return [{ pid, prompt, threadId, turnId, fragments: 1 }]
}

// WebKit keeps its GPU helper for about a minute after the last page closes.
// That is a cost of the preview, so it stays in the app totals and is reported.
// Only the exact helper that drew a preview qualifies, never a page process.
export function keptGpuHelper(row, ranges, samples) {
  return (
    row.role === 'com.apple.WebKit.GPU' &&
    row.at >= ranges[0].from &&
    samples.some(
      (s) =>
        ranges.some(({ from, to }) => s.at >= from && s.at < to) &&
        s.rows.some((r) => r.role === row.role && r.pid === row.pid && r.startUs === row.startUs)
    )
  )
}

function afterClose(kept, closedAt, samples) {
  const rows = kept.filter((row) => row.at >= closedAt)
  if (!rows.length) return null
  return {
    peakMiB: Math.max(...rows.map((row) => row.footprintBytes)) / 1024 ** 2,
    lastSeenMs: rows.at(-1).at - closedAt,
    // The sampling can end before the helper does.
    aliveAtEnd: rows.at(-1).at === samples.at(-1).at
  }
}

// Use the runner's existing exclusion collector. Attribution, foreground,
// appearance, coverage and beta renderer requirements still apply.
export function checkPreviewEvidence(record, require) {
  const { marks, samples, client } = record
  const expected = previewSteps.filter((step) => step.op === 'mark').map((step) => step.name)
  assert.deepEqual(
    marks.map((m) => m.name),
    expected,
    'incomplete preview route'
  )
  const first = marks.find((m) => m.name === 'inline').state
  assert.ok(first.session_id && first.turn_id)
  const native = client === 'gpui'
  const phases = { previewHidden: [] }
  const ranges = []
  for (const [i, m] of marks.entries()) {
    const { name, at, state } = m
    const open = ['inline', 'expanded', 'collapsed'].includes(name)
    if (open) {
      require(state.session_id === first.session_id &&
        state.turn_id === first.turn_id &&
        state.status === 'completed', 'preview changed Session or Turn')
    } else {
      require(!state.session_id && !state.turn_id, 'expected New session')
    }
    if (native) {
      assert.deepEqual(state.pages, pages(Number(open), name === 'expanded'), 'native views at ' + name)
    } else {
      const frame = state.frame
      require(frame?.count === Number(open) &&
        frame?.tab === (open ? first.session_id : '#new-session') &&
        frame?.live === open &&
        frame?.expanded === (name === 'expanded'), 'beta preview state at ' + name)
    }
    if (name === 'send' || name === 'reopen') ranges.push({ from: at })
    if (name === 'expanded') {
      const elapsed = marks[i + 1].at - at
      require(elapsed >= visibleMs - 500 && elapsed <= visibleMs + 500, 'unexpected expanded dwell')
      const live = samples.filter((s) => s.at >= at && s.at < marks[i + 1].at)
      if (native)
        require(live.length >= 5 &&
          live.every((s) =>
            s.rows.some((r) => r.role.startsWith('com.apple.WebKit.WebContent'))
          ), 'missing live WebContent')
    }
    if (name === 'hidden') {
      ranges.at(-1).to = at
      const end = marks[i + 1].at
      const interval = samples.filter((s) => s.at >= at && s.at < end)
      require(end - at >= hiddenMs - 50 && interval.length >= 5, 'short hidden idle')
      phases.previewHidden.push(interval)
    }
  }
  const final = ranges.at(-1).to
  for (const seconds of [30, 60]) {
    const elapsed = marks.find((m) => m.name === 'after' + seconds).at - final
    require(Math.abs(elapsed - seconds * 1000) <= 1000, 'misaligned hidden recovery')
  }
  if (native) {
    const before = samples.filter((s) => s.at < ranges[0].from)
    require(before.length >= 5 &&
      before.every((s) => s.complete) &&
      !record.sampleErrors.some((e) => e.at < ranges[0].from), 'incomplete pre-preview attribution')
    const outside = samples
      .flatMap(attempts)
      .filter((s) => !ranges.some(({ from, to }) => s.at >= from && s.at < to))
      .flatMap((s) =>
        s.rows
          .filter((r) => r.role.startsWith('com.apple.WebKit.'))
          .map(({ pid, startUs, role, footprintBytes }) => ({ at: s.at, pid, startUs, role, footprintBytes }))
      )
    const kept = outside.filter((row) => keptGpuHelper(row, ranges, samples))
    record.previewWeb = { ranges, outside, afterClose: afterClose(kept, final, samples) }
    require(kept.length === outside.length, 'WebKit before preview or after teardown')
  }
  return phases
}
