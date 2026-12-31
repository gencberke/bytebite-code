// What a person has on screen for most of a day, in one short launch: the
// animated New session, a settled conversation, scrolling, typing, the window
// behind another app, the hidden app and a second Session at work. Both
// clients run the same store, schedule and dwell times.
import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { jsonLines, until } from '../native/codex-app.mjs'
import { SCROLL_STEP_PX } from '../native/measurement-scroll-back.mjs'
import { composerReady } from '../native/measurement-page.mjs'
import { helperLaunches } from './measurement-counters.mjs'
import { pageHistory } from './measurement-history.mjs'
import { pacedOutcomes, startPaced } from './measurement-pacing.mjs'
import {
  deviceCounters,
  distribution,
  footprint,
  groups,
  phaseCounters,
  sceneMetrics,
  viewWork,
  withoutObserver
} from './measurement-results.mjs'

const prompt = 'Acceptance everyday'
const prefix = 'Codex peer is working.'
// Eighteen seconds of steady output outlast the tab switch and the sample.
const stream = { totalBytes: 1680, fragments: 240, perTick: 1, intervalMs: 75 }
const settleMs = 8000
const dwellMs = 10000
const animatedMs = 20000
// Two dwells, their settling, and the time macOS takes to change the front app.
const awayMs = 38000
const legs = [-SCROLL_STEP_PX, SCROLL_STEP_PX].map((delta) => ({ kind: 'scroll', count: 24, everyMs: 104, delta }))
// Saved runs of the same 24 steps passed 13 Turns (beta) and 17 (GPUI).
const leastTurns = 5
// Not a multiple of a display frame, so keys land all over the frame.
const typing = { kind: 'type', count: 40, everyMs: 157 }
export const everydayRoute = {
  name: 'everyday',
  store: 'stream2000',
  prompt,
  stream,
  animatedMs,
  settleMs,
  dwellMs,
  awayMs,
  scrolls: legs,
  typing
}

const mark = (name) => ({ op: 'mark', name })
const pause = (ms) => ({ op: 'sleep', ms })
const wait = (state) => ({ op: 'wait', state })
const conversation = { session: true, status: 'completed', history_at_end: true }
export const everydaySteps = [
  wait({ online: true, sessions: 1, onboarding: false, session: false, editor: true, sidebar: true, activity: false }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850 }),
  pause(dwellMs),
  mark('newSession'),
  pause(animatedMs),
  mark('opening'),
  { op: 'sidebar', control: 'activity' },
  wait({ activity: true }),
  { op: 'sidebar', control: 'open' },
  wait({ ...conversation, history: true, editor: true }),
  { op: 'pointer', action: 'move', x: 760, y: 360 },
  // Past the five seconds in which an unused caret keeps blinking.
  pause(settleMs),
  mark('settled'),
  pause(dwellMs),
  mark('scroll'),
  ...legs.map(({ count, everyMs, delta }) => ({
    op: 'repeat',
    count,
    every_ms: everyMs,
    // GPUI's pixel wheel delta is positive towards earlier messages.
    input: { scroll: { x: 760, y: 360, delta: -delta } }
  })),
  mark('scrolled'),
  wait({ ...conversation, editor: true, draft_bytes: 0 }),
  pause(1000),
  mark('typing'),
  { op: 'repeat', count: typing.count, every_ms: typing.everyMs, input: 'type' },
  mark('typed'),
  pause(1000),
  mark('away'),
  pause(awayMs),
  wait({ visible: true, active_window: true }),
  mark('returned'),
  { op: 'action', action: 'new_tab' },
  wait({ session: false, editor: true, draft_bytes: 0 }),
  { op: 'text', text: prompt },
  { op: 'key', key: 'enter' },
  wait({ sessions: 2, status: 'working', reply: true, draft_bytes: 0 }),
  { op: 'action', action: 'previous_tab' },
  wait({ ...conversation, draft_bytes: typing.count }),
  pause(1500),
  mark('background'),
  pause(dwellMs),
  mark('backgroundEnd'),
  { op: 'action', action: 'next_tab' },
  wait({ status: 'completed', reply_bytes: prefix.length + stream.totalBytes }),
  mark('finished'),
  pause(900)
]

const scored = ['newSession', 'settled', 'scroll', 'typing', 'background']
const onConversation = ['settled', 'scroll', 'scrolled', 'typing', 'typed', 'away', 'returned', 'background']
onConversation.push('backgroundEnd')

export function everydayMarks(marks) {
  return marks.map((m) => ({
    ...m,
    round: 1,
    active: scored.includes(m.name),
    screen: onConversation.includes(m.name) ? 'conversation' : 'newSession'
  }))
}

export async function prepareEveryday(control) {
  await writeFile(join(control, 'measure-stream.json'), JSON.stringify(stream))
}

async function streamEmitted(control) {
  return (await jsonLines(join(control, 'peer.jsonl'))).some((e) => e.stage === 'measure-stream-emitted')
}

// The peer completes its Turn once this file exists, whatever it has sent.
async function completeStream(control) {
  await until(() => streamEmitted(control), 'background stream emitted', 40000)
  await writeFile(join(control, 'continue'), '')
}

// Both states change nothing in the app itself. The unlocked desktop shows a
// windowless helper in front for the first and hides the host for the second.
async function leaveWindow({ record, counter, host }) {
  const { startUs } = record.samples.flatMap((s) => s.rows).find((r) => r.role === 'host' && r.pid === host)
  const { binary } = record
  const reaches = async (wanted, name) =>
    until(
      async () => {
        const s = await counter(host, binary)
        assert.ok(s.unlocked, 'screen locked')
        return s.active === (wanted === 'front') && s.hidden === (wanted === 'hidden')
      },
      'window ' + name,
      5000
    )
  record.away = []
  const dwell = async (name) => {
    await sleep(2000)
    const from = Date.now()
    await sleep(dwellMs)
    record.away.push({ name, from, to: Date.now() })
  }
  const held = counter.hold(host, binary, startUs, dwellMs + 4000)
  try {
    await reaches('behind', 'behind another app')
    await dwell('unfocused')
  } finally {
    await held
  }
  try {
    if (!(await counter(host, binary)).active) await counter.visibility(host, binary, startUs, 'restore')
    await reaches('front', 'back in front')
    await counter.visibility(host, binary, startUs, 'hide')
    await reaches('hidden', 'hidden')
    await dwell('hidden')
  } finally {
    await counter.visibility(host, binary, startUs, 'restore')
  }
  await reaches('front', 'restored')
}

export async function driveEverydayGates({ child, record, root, counter }) {
  // Reading the journal cannot drive a frame in the app.
  const journal = join(root, 'evidence', 'events.jsonl')
  const reached = async (name, timeout) => {
    await until(
      async () => {
        assert.ok(child.exitCode === null && !child.signalCode, 'host exited')
        return (await jsonLines(journal)).some((e) => e.op === 'mark' && e.name === name)
      },
      'GPUI reached ' + name,
      timeout
    )
  }
  await sleep(dwellMs + animatedMs + settleMs)
  await reached('away', 90000)
  const since = Date.now()
  await leaveWindow({ record, counter, host: child.pid })
  assert.ok(Date.now() - since < awayMs, 'the window came back after its slot')
  const control = join(root, 'control')
  await reached('backgroundEnd', 60000)
  // Read right after the sample: the peer's journal carries no times.
  record.streamEndedInSample = await streamEmitted(control)
  await completeStream(control)
}

export async function runBrowserEveryday(app, checkpoint, { record, counter, host }) {
  const { browser } = app
  const observe = async (name) => checkpoint(name, await browser.execute(pageHistory))
  const atEnd = async () => (await browser.execute(pageHistory)).history_at_end
  const tabs = '[data-slot="session-tab"]'
  await sleep(dwellMs)
  await checkpoint('newSession')
  await sleep(animatedMs)
  await checkpoint('opening')
  const activity = browser.$('button[aria-label="Activity view"]')
  await activity.click()
  await until(async () => (await activity.getAttribute('aria-pressed')) === 'true', 'Activity view')
  await browser.$('[data-session-row-id] [role="button"]').click()
  await until(atEnd, 'generated conversation at its end')
  const id = (await browser.execute(pageHistory)).session_id
  const input = () => browser.$('textarea[aria-label="Message"]')
  await input().click({ button: 'left' })
  await browser.action('pointer').move({ x: 760, y: 360 }).perform()
  await sleep(settleMs)
  await observe('settled')
  await sleep(dwellMs)
  await observe('scroll')
  for (const leg of legs) await startPaced(browser, leg)
  await observe('scrolled')
  record.scrolls = await pacedOutcomes(browser, ...legs)
  await until(atEnd, 'conversation back at its end')
  await sleep(1000)
  await observe('typing')
  await startPaced(browser, typing)
  await observe('typed')
  ;[record.typing] = await pacedOutcomes(browser, typing)
  await sleep(1000)
  await observe('away')
  const since = Date.now()
  await leaveWindow({ record, counter, host })
  await sleep(Math.max(0, awayMs - (Date.now() - since)))
  // The expected blur and hide of this slot must not mark later phases.
  await browser.execute(() => {
    window.__measureFocusLost = !document.hasFocus() || document.hidden
  })
  await observe('returned')
  await browser.$('button[aria-label="New session tab"]').click()
  await composerReady(browser)
  await input().setValue(prompt)
  await browser.keys('Enter')
  await until(
    async () => (await app.latestStatus()) === 'working' && (await app.text()).includes(prefix),
    'second Session at work'
  )
  await browser.$('[data-tab-handle="' + id + '"]').click()
  await until(atEnd, 'first conversation again')
  await sleep(1500)
  await observe('background')
  await sleep(dwellMs)
  await observe('backgroundEnd')
  record.streamEndedInSample = await streamEmitted(app.control)
  await browser.$(tabs + ':not([data-current]) [data-tab-handle]').click()
  await completeStream(app.control)
  await until(async () => (await app.latestStatus()) === 'completed', 'second Session completed')
  await checkpoint('finished')
  await sleep(900)
}

export function verifyEverydayPeer(events) {
  const starts = events.filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
  assert.equal(starts.length, 1, 'expected one send')
  const {
    pid,
    value: { params }
  } = starts[0]
  assert.deepEqual(
    params.input.filter((i) => i.type === 'text').map((i) => i.text),
    [prompt]
  )
  const emitted = events.filter((e) => e.stage === 'measure-stream-emitted')
  assert.deepEqual(
    emitted.map((e) => e.value.bytes),
    [stream.totalBytes]
  )
  assert.deepEqual(
    events.filter((e) => e.stage === 'terminal').map((e) => e.value),
    ['completed']
  )
  const deltas = events.filter((e) => e.stage === 'sent' && e.value.method === 'item/agentMessage/delta')
  assert.equal(deltas.length, 1 + stream.fragments)
  return [{ pid, prompt, threadId: params.threadId, fragments: deltas.length }]
}

export function analyzeEveryday(record) {
  record.marks = everydayMarks(record.marks)
  const { marks, samples, away } = record
  const reasons = new Set()
  const require = (ok, reason) => {
    if (!ok) reasons.add(reason)
  }
  if (record.diagnostic) reasons.add('background diagnostic, no paired score')
  const expected = everydaySteps.filter((s) => s.op === 'mark').map((s) => s.name)
  assert.deepEqual(
    marks.map((m) => m.name),
    expected,
    'incomplete everyday route'
  )
  const at = (name) => marks.find((m) => m.name === name)
  const { dark, reduce_motion, scale } = at('newSession').state
  const first = samples.find((s) => s.at >= at('newSession').at)
  const { sessionId } = record.historySeed
  record.conditions = {
    dark,
    reduce_motion,
    scale,
    power: first?.power,
    lowPower: first?.device?.lowPower,
    sessionId,
    workload: record.route
  }
  require(reduce_motion === false, 'Full Motion required')
  require(marks
    .slice(1)
    .every(
      ({ state: s }) =>
        s.width === 1280 &&
        s.height === 850 &&
        s.scale === scale &&
        s.dark === dark &&
        s.reduce_motion === reduce_motion
    ), 'viewport or settings changed')
  require(marks.every(({ state: s }) => s.visible && s.active_window && !s.fault), 'window inactive or fault')
  require(onConversation.every((name) => at(name).state.session_id === sessionId), 'wrong conversation on screen')
  for (const name of ['settled', 'scroll', 'typing', 'background'])
    require(at(name).state.history_at_end === true, 'conversation not at its end')
  require(at('typing').state.draft_bytes === 0 &&
    ['typed', 'background', 'backgroundEnd'].every(
      (name) => at(name).state.draft_bytes === typing.count
    ), 'typed draft missing')
  require(record.streamEndedInSample === false, 'background stream ended early')
  const { turnIds } = record.historySeed
  const [up, down] = legs.map(({ count }, i) => {
    const seen = record.scrolls?.[i]?.seen ?? []
    return seen.length === count ? turnIds.indexOf(seen.at(-1)) : -1
  })
  require(up >= 0 &&
    turnIds.length - 1 - up >= leastTurns &&
    down - up >= leastTurns, 'the conversation did not scroll')

  // Each phase states its own window, so a lost focus excludes only a run
  // that depended on it, and an expected one is proven instead of assumed.
  const phases = {}
  for (const name of scored) {
    const i = marks.findIndex((m) => m.name === name)
    phases[name] = { from: marks[i].at, to: marks[i + 1].at, active: true, hidden: false }
  }
  for (const name of ['unfocused', 'hidden']) {
    const slot = away?.find((a) => a.name === name)
    require(slot, 'missing ' + name + ' sample')
    if (slot) phases[name] = { ...slot, active: false, hidden: name === 'hidden' }
  }
  const metrics = {}
  const missing = []
  for (const [phase, { from, to, active, hidden }] of Object.entries(phases)) {
    const rows = samples.filter((s) => s.at >= from && s.at < to)
    if (rows.length < 5 || rows[0].at > from + 1000 || rows.at(-1).at < to - 1000) {
      reasons.add('insufficient ' + phase + ' coverage')
      continue
    }
    require(rows.every((s) => s.active === active && s.hidden === hidden), 'unexpected window state in ' + phase)
    require(rows.every((s, i) => !i || s.at - rows[i - 1].at <= 1000), 'sampling gap')
    require(rows.every((s) => s.unlocked && s.power === first.power && s.thermal < 2), 'screen, power or thermal state')
    require(rows.every(
      (s) =>
        s.complete &&
        s.rows.filter((r) => r.role === 'host').length === 1 &&
        s.rows.every((r) => !r.missing && !r.incomplete && r.startUs > 0 && Number.isFinite(r.footprintBytes))
    ), 'incomplete process attribution')
    const web = (s) => s.rows.filter((r) => r.role.startsWith('com.apple.WebKit.'))
    if (record.client === 'gpui')
      require(rows.every((s) => !web(s).length), 'unexpected WebKit process in candidate coalition')
    else require(rows.every((s) => web(s).some((r) => r.pid === record.renderer.webContent)), 'renderer missing')
    const quiet = withoutObserver([rows], marks)
    for (const [name, accept] of Object.entries(groups)) {
      const prefix = name + '.' + phase
      const sizes = rows.map((s) => footprint(s, accept))
      metrics[prefix + '.medianMiB'] = distribution(sizes).median
      metrics[prefix + '.peakMiB'] = Math.max(...sizes)
      phaseCounters(metrics, missing, prefix + '.quiet', quiet, accept)
    }
    deviceCounters(metrics, phase, quiet)
  }
  sceneMetrics(metrics, 'newSession', at('newSession'), at('opening'), metrics['app.newSession.quiet.cpuPercent'])
  const latencies = (record.typing?.latency_ms ?? []).filter(Number.isFinite).sort((a, b) => a - b)
  require(latencies.length === typing.count, 'missing keystroke observation')
  record.helpers = helperLaunches(samples)
  record.diagnostics = { launchToUsableUpperBoundMs: at('usable').at - record.launchAt }
  if (latencies.length) {
    record.diagnostics.typedToFrameMedianMs = distribution(latencies).median
    record.diagnostics.typedToFrameP95Ms = latencies[Math.ceil(latencies.length * 0.95) - 1]
  }
  if (record.client === 'gpui') record.work = viewWork(marks, record.turns)
  record.metrics = metrics
  record.missing = missing
  record.reasons = [...reasons]
  record.status = reasons.size ? 'excluded' : 'measured'
}
