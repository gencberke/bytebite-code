import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { hostPid } from '../native/app-quit.mjs'
import { jsonLines, until } from '../native/codex-app.mjs'
import { MeasuredApp } from '../native/measurement-app.mjs'
import { composerReady } from '../native/measurement-page.mjs'
import { focusAtLaunch, watchFocus } from '../native/measurement-window-phases.mjs'
import { hiddenDwell, nativeHidden, withHiddenSlot } from './measurement-hidden.mjs'
import { monitor } from './measurement-counters.mjs'
import { drivePaneGates, paneMarks, paneSteps, runBrowserPanes, verifyPanePeer } from './measurement-panes.mjs'
import { previewMarks, previewSteps, readFrame, runBrowserPreview, verifyPreviewPeer } from './measurement-preview.mjs'
import { historyMarks, historySteps, scrollHistory } from './measurement-history.mjs'
import {
  driveEverydayGates,
  everydayMarks,
  everydaySteps,
  runBrowserEveryday,
  verifyEverydayPeer
} from './measurement-everyday.mjs'
import { countSceneFrames, pacedOutcomes, startPaced } from './measurement-pacing.mjs'
import { samplingMs } from './measurement-cadence.mjs'
import { armRenderRound } from './measurement-paint.mjs'
import { markScreens } from './measurement-results.mjs'

export const protocol = 'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1'
const prompts = ['Acceptance flow 0', 'Acceptance flow 1', 'Acceptance flow 2']
const prefix = 'Codex peer is working.'
// Keep the full text inside the bounded history preview on both clients.
export const stream = { totalBytes: 448, fragments: 64, perTick: 1, intervalMs: 75 }
// The scripted peer polls every 10 ms. Three one-byte fragments on the
// fifth tick keep the burst near 60 fragments/s within the shared preview.
export const denseStream = { totalBytes: 300, fragments: 300, perTick: 3, intervalMs: 45 }
const cycles = 6
const toggleMs = 350
const settleMs = 6000
// Driver 2 schedules input inside both apps. Driver 1 journalled or sent a
// command for every toggle, so its toggle figures hold more observer cost.
export const route = { prompts, warmupRounds: 1, cycles, toggleMs, settleMs, streamKey: 'x', driver: 2 }
const toggles = { kind: 'toggle_sidebar', count: cycles * 2, everyMs: toggleMs }
const toggled = Array.from({ length: toggles.count }, (_, i) => i % 2 === 1)
const mark = (name) => ({ op: 'mark', name })
const pause = (ms) => ({ op: 'sleep', ms })
const wait = (state) => ({ op: 'wait', state })
const baselineSteps = (stream) => [
  wait({ online: true, sessions: 200, onboarding: false, session: false, editor: true, draft_bytes: 0, sidebar: true }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  // The idle checkpoint after the resize verifies the client area.
  pause(5000),
  mark('idle'),
  pause(5000),
  ...prompts.flatMap((prompt, round) => [
    ...(round
      ? [
          pause(settleMs),
          { op: 'action', action: 'new_session' },
          wait({ sessions: 200 + round, session: false, editor: true, draft_bytes: 0, sidebar: true })
        ]
      : []),
    mark('toggle'),
    // Each outcome is read at the end of its dwell and journalled once.
    { op: 'repeat', count: toggles.count, every_ms: toggleMs, input: 'toggle_sidebar' },
    mark('toggled'),
    { op: 'text', text: prompt },
    mark('send'),
    { op: 'key', key: 'enter' },
    wait({ sessions: 201 + round, status: 'working', reply: true, draft_bytes: 0, editor: true }),
    mark('stream'),
    { op: 'text', text: route.streamKey },
    wait({ status: 'working', reply_bytes: prefix.length + stream.totalBytes, draft_bytes: 1 }),
    mark('stop'),
    { op: 'click_stop' },
    wait({ status: 'interrupted', turns: 1, draft_bytes: 1 }),
    mark('interrupted')
  ]),
  pause(30000),
  mark('after30'),
  pause(30000),
  mark('after60'),
  pause(900)
]

async function pageState(browser, checkReady) {
  return browser.execute((checkReady) => {
    const root = document.documentElement
    const turns = document.querySelectorAll('[data-turn-status]')
    const turn = turns.length === 1 ? turns[0].dataset : null
    const inputs = document.querySelectorAll('textarea[aria-label="Message"]')
    const ready = {}
    if (checkReady) {
      const visible = (node) => {
        if (!node) return false
        const rect = node.getBoundingClientRect()
        return (
          rect.width > 0 &&
          rect.height > 0 &&
          node.contains(document.elementFromPoint(rect.x + rect.width / 2, rect.y + rect.height / 2))
        )
      }
      const input = inputs[0]
      ready.composerReady =
        inputs.length === 1 &&
        !input.readOnly &&
        !input.disabled &&
        document.activeElement === input &&
        visible(input) &&
        turns.length === 0
      ready.rowVisible = [...document.querySelectorAll('[data-session-row-id]')].some(visible)
      ready.engineReady = !!document.querySelector('[data-engine-ready="true"]')
      ready.readyAt = Date.now()
    }
    return {
      ...ready,
      status: turn?.turnStatus ?? null,
      turn_id: turn?.turnId ?? null,
      session_id: turn?.sessionId ?? null,
      draft_bytes: inputs.length === 1 ? new TextEncoder().encode(inputs[0].value).length : null,
      active_window: document.hasFocus() && !window.__measureFocusLost,
      visible: !document.hidden,
      width: innerWidth,
      height: innerHeight,
      scale: devicePixelRatio,
      dark: root.classList.contains('dark'),
      reduce_motion: root.dataset.motion
        ? root.dataset.motion === 'reduced'
        : matchMedia('(prefers-reduced-motion: reduce)').matches,
      material: root.dataset.windowMaterial ?? 'off',
      sidebar_rows: document.querySelectorAll('[data-session-row-id]').length,
      scene_frames: window.__sceneFrames ?? null
    }
  }, checkReady)
}

export async function tauri({ binary, scratch, root, service, counter, record }) {
  const app = new MeasuredApp({
    service,
    binary,
    root: scratch,
    id: 'trial',
    scenario: record.route.scenario ?? 'measure-stream',
    // Keep the legacy response-cloning IPC wrapper out of the paired run.
    pageProbe: false,
    workspace: join(root, 'workspace')
  })
  app.control = join(root, 'control')
  if (record.diagnostic) app.environment.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND = '1'
  else focusAtLaunch(app, root, binary)
  const focus = app.onSession
  app.onSession = async (browser) => {
    record.launchAt = app.launchAt
    record.sessionAt = app.sessionAt
    record.paint = await browser.execute(() =>
      performance
        .getEntriesByType('paint')
        .map((entry) => ({ name: entry.name, at: performance.timeOrigin + entry.startTime }))
    )
    if (focus) return focus(browser)
    await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    return JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
  }
  // Start attribution as soon as the acceptance host writes its PID, even
  // when WebDriver attaches well after the first paint.
  let stop
  let closed = false
  let pinned
  const controlPath = app.control
  const launch = setInterval(async () => {
    const pid = await hostPid(controlPath).catch(() => null)
    if (!closed && !stop && pid > 1) {
      pinned = pid
      stop = monitor(record, counter, pid, binary)
      clearInterval(launch)
    }
  }, 40)
  try {
    await app.measure(async () => {
      const browser = app.browser
      const { host, webContent, valid } = app.firstLook
      assert.ok(valid && host > 1 && webContent > 1 && host !== webContent)
      record.renderer = app.firstLook
      if (!stop) {
        clearInterval(launch)
        pinned = host
        stop = monitor(record, counter, host, binary)
      }
      assert.equal(pinned, host)
      const checkpoint = async (name, extra) => {
        if (record.route.name === 'preview') extra = { frame: await browser.execute(readFrame) }
        const at = Date.now()
        record.marks.push({
          name,
          at,
          state: { ...(await pageState(browser, name === 'usable' && !!record.frameDiagnostic)), ...extra }
        })
      }
      await composerReady(browser)
      await browser.$('[data-session-row-id]').waitForExist({ timeout: 10000 })
      await watchFocus(browser)
      await countSceneFrames(browser)
      await checkpoint('usable')
      await browser.setWindowSize(1280, 850)
      if (record.route.name === 'history') {
        await scrollHistory(browser, checkpoint)
        await stop()
        return
      }
      if (record.route.name !== 'everyday') {
        await sleep(5000)
        await checkpoint('idle')
        await sleep(5000)
      }
      if (record.route.name === 'preview') {
        await runBrowserPreview(app, checkpoint)
        await stop()
        if (record.measureHidden) await hiddenDwell(record, counter, host)
        return
      }
      if (record.route.name === 'everyday') {
        await runBrowserEveryday(app, checkpoint, { record, counter, host })
        await stop()
        return
      }
      if (record.route.name === 'panes') {
        await runBrowserPanes(app, checkpoint)
        await stop()
        return
      }
      for (const [round, prompt] of prompts.entries()) {
        if (round) {
          await sleep(settleMs)
          await app.newSession()
          await composerReady(browser)
        }
        await checkpoint('toggle')
        // The unscored warm-up also proves the real pointer path.
        if (round < record.route.warmupRounds) await clickToggles(browser)
        else await startPaced(browser, toggles)
        await checkpoint('toggled')
        if (round >= record.route.warmupRounds)
          assert.deepEqual(
            (await pacedOutcomes(browser, toggles))[0].seen,
            toggled,
            'sidebar toggle did not take effect'
          )
        const input = browser.$('textarea[aria-label="Message"]')
        assert.equal(await input.getValue(), '', 'fresh Session must have an empty draft')
        await input.setValue(prompt)
        assert.equal(await input.getValue(), prompt)
        await browser.execute(armRenderRound, round, prompt, prefix, record.frameDiagnostic ? samplingMs : 0)
        await checkpoint('send')
        await browser.keys('Enter')
        await until(
          async () => (await app.latestStatus()) === 'working' && (await app.text()).includes(prefix),
          'partial reply'
        )
        const draft = browser.$('textarea[aria-label="Message"]')
        await until(async () => (await draft.getValue()) === '', 'sent draft cleared')
        // A DOM update may precede the callback that observes it. As on
        // GPUI, finish observing the first partial before the next input.
        await until(
          () =>
            browser.execute((round) => {
              const row = window.__pairedRender?.rows.find((r) => r.round === round && r.kind === 'send')
              return Number.isFinite(row?.renderMs) && !row.error
            }, round),
          'observed first partial before typing',
          6000
        )
        await checkpoint('stream')
        await browser.keys(route.streamKey)
        // Watch the peer's file only. The stop checkpoint reads the edit, and
        // everything that inspects the page waits until the phase is closed.
        await app.waitForPeer('measure-stream-emitted', round + 1, 15000)
        await checkpoint('stop')
        const expected = await readFile(join(app.control, 'measure-stream-text.txt'), 'utf8')
        const compact = (s) => s.replace(/\s+/g, '')
        await until(async () => compact(await app.text()) === compact(prefix + expected), 'all fragments visible')
        const button = browser.$('button[aria-label="Stop the agent"]')
        await button.waitForEnabled({ timeout: 3000 })
        // The embedded driver's plain element click calls el.click() and
        // skips mouseup. Click options select the W3C pointer action path.
        await button.click({ button: 'left' })
        await until(async () => (await app.latestStatus()) === 'interrupted', 'interrupted turn')
        await checkpoint('interrupted')
        assert.equal(
          await browser.$('textarea[aria-label="Message"]').getValue(),
          route.streamKey,
          'draft survived Stop'
        )
      }
      await sleep(30000)
      await checkpoint('after30')
      await sleep(30000)
      await checkpoint('after60')
      await sleep(900)
      await stop()
      record.renderRows = await browser.execute(() => window.__pairedRender?.rows ?? [])
    })
  } finally {
    closed = true
    clearInterval(launch)
    await stop?.()
  }
  record.marks = annotate(record.route, record.marks)
  record.startup = app.events.filter((e) => e.event.startsWith('startup.') || e.event === 'renderer.connected')
}

async function clickToggles(browser) {
  for (let i = 0; i < toggles.count; i++) {
    const label = i % 2 === 0 ? 'Hide sidebar' : 'Show sidebar'
    const next = i % 2 === 0 ? 'Show sidebar' : 'Hide sidebar'
    await browser.$('button[aria-label="' + label + '"]').click()
    await browser.$('button[aria-label="' + next + '"]').waitForDisplayed({ timeout: 5000 })
    await sleep(toggleMs)
  }
}

function annotate(route, marks) {
  if (route.name === 'everyday') return everydayMarks(marks)
  if (route.name === 'preview') return previewMarks(marks)
  if (route.name === 'history') return historyMarks(marks)
  if (route.name === 'panes') return paneMarks(marks)
  return markScreens(marks, route.warmupRounds)
}

export async function gpui({ binary, root, counter, record, trace }) {
  const history = record.route.name === 'history'
  const panes = record.route.name === 'panes'
  const preview = record.route.name === 'preview'
  const everyday = record.route.name === 'everyday'
  const steps = everyday
    ? everydaySteps
    : record.measureHidden
      ? withHiddenSlot(previewSteps)
      : preview
        ? previewSteps
        : history
          ? historySteps
          : panes
            ? paneSteps
            : baselineSteps(record.stream)
  const program = join(root, 'steps.json')
  const control = join(root, 'control')
  assert.ok(steps.length <= 128, 'GPUI acceptance step budget exceeded')
  await writeFile(program, JSON.stringify(steps))
  const env = {
    ...process.env,
    ...(record.diagnostic ? { BYTEBITE_CODE_NATIVE_OCCLUDED: '1' } : {}),
    ...(preview
      ? {}
      : history || everyday
        ? { BYTEBITE_CODE_NATIVE_MEASURE_HISTORY: '1' }
        : panes
          ? { BYTEBITE_CODE_NATIVE_MEASURE_PANES: '1' }
          : { BYTEBITE_CODE_NATIVE_MEASURE_RENDER: '1' }),
    ...(record.frameDiagnostic ? { BYTEBITE_CODE_NATIVE_CALLBACK_MS: String(samplingMs) } : {}),
    BYTEBITE_CODE_DATA_DIR: join(root, 'store'),
    BYTEBITE_CODE_WORKSPACE: join(root, 'workspace'),
    BYTEBITE_CODE_CODEX_CONTROL_DIR: control,
    BYTEBITE_CODE_CODEX_EXECUTABLE: join(dirname(binary), 'bytebite-code-scripted-codex'),
    BYTEBITE_CODE_CODEX_SCENARIO: record.route.scenario ?? 'measure-stream',
    CODEX_HOME: join(root, 'store', 'codex-home')
  }
  await mkdir(env.CODEX_HOME, { mode: 0o700 })
  record.launchAt = Date.now()
  const child = spawn(binary, ['--acceptance-steps', program], { env, stdio: ['ignore', 'ignore', 'pipe'] })
  const exit = once(child, 'close')
  // Cover the initial animated screen and the three stream intervals.
  const profiler =
    trace &&
    spawn(
      '/usr/bin/xcrun',
      [
        'xctrace',
        'record',
        '--template',
        'Time Profiler',
        '--attach',
        String(child.pid),
        '--no-prompt',
        '--time-limit',
        '60s',
        '--output',
        trace
      ],
      { stdio: ['ignore', 'inherit', 'inherit'] }
    )
  const recorded = profiler && once(profiler, 'close')
  let stderr = ''
  child.stderr.setEncoding('utf8').on('data', (chunk) => {
    stderr = (stderr + chunk).slice(-4096)
  })
  const stop = monitor(record, counter, child.pid, binary)
  const timeout = setTimeout(() => child.kill('SIGTERM'), 245000)
  const hard = setTimeout(() => child.kill('SIGKILL'), 250000)
  try {
    const hidden =
      record.measureHidden &&
      nativeHidden({ child, record, root, counter, stop, steps }).catch((error) => {
        if (child.exitCode === null && !child.signalCode) child.kill('SIGTERM')
        return error
      })
    const gates =
      (panes || everyday) &&
      (panes ? drivePaneGates(root) : driveEverydayGates({ child, record, root, counter })).catch((error) => {
        if (child.exitCode === null) child.kill('SIGTERM')
        return error
      })
    const [code, signal] = await exit
    record.exit = { code, signal }
    if (recorded) assert.equal((await recorded)[0], 0, 'Time Profiler recording failed')
    const hiddenError = await hidden
    record.events = await jsonLines(join(root, 'evidence', 'events.jsonl'))
    const marks = record.events.filter((e) => e.op === 'mark')
    record.marks = annotate(record.route, marks)
    const lastEvent = record.events.at(-1)
    if (lastEvent?.result === 'failed') throw Error(lastEvent.error || stderr)
    if (hiddenError) throw hiddenError
    const gateError = await gates
    if (gateError) throw gateError
    assert.equal(code, 0, stderr)
    assert.equal(record.events.at(-1)?.result, 'passed', stderr)
    assert.ok(record.marks.length && record.marks.every((m) => m.protocol === protocol))
    if (history) {
      assert.equal(record.events.filter((e) => e.op === 'scroll').length, record.route.stepsPerLeg * 2)
      return
    }
    if (everyday) {
      const series = record.events.filter((e) => e.op === 'repeat').map((e) => e.state.repeated)
      assert.equal(series.length, 3)
      record.typing = series.pop()
      record.scrolls = series
    }
    if (panes || preview || everyday) return
    const probes = record.events.filter((event) => event.op === 'render_probe')
    record.renderRows = probes.length === 1 && Array.isArray(probes[0].rows) ? probes[0].rows : []
    const series = record.events.filter((event) => event.op === 'repeat')
    assert.equal(series.length, prompts.length)
    for (const { state } of series) assert.deepEqual(state.repeated.seen, toggled, 'sidebar toggle did not take effect')
  } finally {
    clearTimeout(timeout)
    clearTimeout(hard)
    await stop()
  }
}

const peerStages = ['turn-started', 'measure-stream-emitted', 'interrupt', 'terminal']

export async function verifyPeer(root, record) {
  const events = await jsonLines(join(root, 'control', 'peer.jsonl'))
  record.peer = events.filter((e) => peerStages.includes(e.stage))
  if (record.route.name === 'history') {
    assert.equal(record.peer.length, 0, 'unexpected provider work during history scroll')
    assert.ok(!events.some((e) => e.stage === 'received' && e.value.method === 'turn/start'), 'unexpected send')
    return
  }
  record.turns =
    record.route.name === 'preview'
      ? verifyPreviewPeer(events)
      : record.route.name === 'panes'
        ? verifyPanePeer(events)
        : record.route.name === 'everyday'
          ? verifyEverydayPeer(events)
          : verifyRounds(events, record.stream)
  record.fragments = record.turns.reduce((n, turn) => n + turn.fragments, 0)
}

export function verifyRounds(events, workload = stream) {
  // The peer may be shared across Sessions, and its first Turn ID is
  // "native-turn" in every thread. Partition by send, then check both IDs.
  const requests = events.flatMap((e, i) => (e.stage === 'received' && e.value.method === 'turn/start' ? [i] : []))
  assert.equal(requests.length, prompts.length, 'one send per round')
  const threads = new Set()
  const turns = []
  const relevant = (e) =>
    peerStages.includes(e.stage) ||
    (e.stage === 'sent' && ['item/agentMessage/delta', 'turn/completed'].includes(e.value.method))
  assert.ok(!events.slice(0, requests[0]).some(relevant), 'unexpected work before the first send')
  for (const [round, start] of requests.entries()) {
    const {
      pid,
      value: { params }
    } = events[start]
    const { threadId } = params
    assert.ok(threadId && !threads.has(threadId), 'expected a fresh Session')
    threads.add(threadId)
    assert.deepEqual(
      params.input.filter((i) => i.type === 'text').map((i) => i.text),
      [prompts[round]]
    )
    const work = events.slice(start, requests[round + 1]).filter(relevant)
    assert.ok(
      work.every((e) => e.pid === pid),
      'provider changed during a Turn'
    )
    const peer = work.filter((e) => peerStages.includes(e.stage))
    assert.deepEqual(
      peer.map((e) => e.stage),
      peerStages
    )
    assert.equal(peer[1].value.bytes, workload.totalBytes)
    assert.equal(peer[3].value, 'interrupted')
    const deltas = work.filter((e) => e.stage === 'sent' && e.value.method === 'item/agentMessage/delta')
    assert.equal(deltas.length, 1 + workload.fragments)
    assert.equal(work[0], peer[0])
    assert.equal(work[1 + deltas.length], peer[1], 'all deltas must precede Stop')
    const { turnId } = deltas[0].value.params
    assert.ok(
      turnId && deltas.every(({ value }) => value.params.threadId === threadId && value.params.turnId === turnId)
    )
    assert.deepEqual(peer[2].value, { threadId, turnId }, 'Stop targeted the measured Turn')
    const terminal = work.filter((e) => e.stage === 'sent' && e.value.method === 'turn/completed')
    assert.equal(terminal.length, 1)
    assert.equal(work.at(-2), terminal[0], 'the interrupted terminal must follow Stop')
    assert.equal(terminal[0].value.params.threadId, threadId)
    assert.equal(terminal[0].value.params.turn.id, turnId)
    assert.equal(terminal[0].value.params.turn.status, 'interrupted')
    turns.push({ round, prompt: prompts[round], pid, threadId, turnId, fragments: deltas.length })
  }
  return turns
}
