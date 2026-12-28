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
import { monitor } from './measurement-counters.mjs'

export const protocol = 'BYTEBITE_CODE_NATIVE_RELEASE_DRIVER_V1'
const prompt = 'Acceptance flow'
const prefix = 'Codex peer is working.'
// Keep the full text inside the bounded history preview on both clients.
export const stream = { totalBytes: 448, fragments: 64, perTick: 1, intervalMs: 75 }
const cycles = 6
const mark = (name) => ({ op: 'mark', name })
const pause = (ms) => ({ op: 'sleep', ms })
const wait = (state) => ({ op: 'wait', state })
const steps = [
  wait({ online: true, sessions: 200, onboarding: false, session: false, editor: true, sidebar: true }),
  mark('usable'),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850 }),
  pause(5000),
  mark('idle'),
  pause(5000),
  mark('toggle'),
  ...Array.from({ length: cycles * 2 }, (_, i) => [
    { op: 'action', action: 'toggle_sidebar' },
    wait({ sidebar: i % 2 === 1 }),
    pause(350)
  ]).flat(),
  mark('toggled'),
  { op: 'text', text: prompt },
  wait({ draft_bytes: prompt.length }),
  mark('send'),
  { op: 'key', key: 'enter' },
  wait({ sessions: 201, status: 'working', reply: true }),
  mark('stream'),
  wait({ status: 'working', reply_bytes: prefix.length + stream.totalBytes, draft_bytes: 0 }),
  mark('stop'),
  { op: 'click_stop' },
  wait({ status: 'interrupted', turns: 1 }),
  mark('interrupted'),
  pause(30000),
  mark('after30'),
  pause(30000),
  mark('after60'),
  pause(900)
]

async function pageState(browser) {
  return browser.execute(() => {
    const root = document.documentElement
    return {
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
      sidebar_rows: document.querySelectorAll('[data-session-row-id]').length
    }
  })
}

export async function tauri({ binary, scratch, root, service, counter, record }) {
  const app = new MeasuredApp({
    service,
    binary,
    root: scratch,
    id: 'trial',
    scenario: 'measure-stream',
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
      const checkpoint = async (name) => {
        const at = Date.now()
        record.marks.push({ name, at, state: await pageState(browser) })
      }
      await composerReady(browser)
      await browser.$('[data-session-row-id]').waitForExist({ timeout: 10000 })
      await watchFocus(browser)
      await checkpoint('usable')
      await browser.setWindowSize(1280, 850)
      await sleep(5000)
      await checkpoint('idle')
      await sleep(5000)
      await checkpoint('toggle')
      for (let i = 0; i < cycles * 2; i++) {
        const label = i % 2 === 0 ? 'Hide sidebar' : 'Show sidebar'
        const next = i % 2 === 0 ? 'Show sidebar' : 'Hide sidebar'
        await browser.$('button[aria-label="' + label + '"]').click()
        await browser.$('button[aria-label="' + next + '"]').waitForDisplayed({ timeout: 5000 })
        await sleep(350)
      }
      await checkpoint('toggled')
      const input = browser.$('textarea[aria-label="Message"]')
      await input.setValue(prompt)
      assert.equal(await input.getValue(), prompt)
      await checkpoint('send')
      await browser.keys('Enter')
      await until(
        async () => (await app.latestStatus()) === 'working' && (await app.text()).includes(prefix),
        'partial reply'
      )
      await checkpoint('stream')
      await app.waitForPeer('measure-stream-emitted', 1, 15000)
      const expected = await readFile(join(app.control, 'measure-stream-text.txt'), 'utf8')
      const compact = (s) => s.replace(/\s+/g, '')
      await until(async () => compact(await app.text()) === compact(prefix + expected), 'all fragments visible')
      const button = browser.$('button[aria-label="Stop the agent"]')
      await button.waitForEnabled({ timeout: 3000 })
      await checkpoint('stop')
      await button.click()
      await until(async () => (await app.latestStatus()) === 'interrupted', 'interrupted turn')
      await checkpoint('interrupted')
      await sleep(30000)
      await checkpoint('after30')
      await sleep(30000)
      await checkpoint('after60')
      await sleep(900)
      await stop()
    })
  } finally {
    closed = true
    clearInterval(launch)
    await stop?.()
  }
  record.startup = app.events.filter((e) => e.event.startsWith('startup.') || e.event === 'renderer.connected')
}

export async function gpui({ binary, root, counter, record }) {
  const program = join(root, 'steps.json')
  const control = join(root, 'control')
  await writeFile(program, JSON.stringify(steps))
  const env = {
    ...process.env,
    ...(record.diagnostic ? { BYTEBITE_CODE_NATIVE_OCCLUDED: '1' } : {}),
    BYTEBITE_CODE_DATA_DIR: join(root, 'store'),
    BYTEBITE_CODE_WORKSPACE: join(root, 'workspace'),
    BYTEBITE_CODE_CODEX_CONTROL_DIR: control,
    BYTEBITE_CODE_CODEX_EXECUTABLE: join(dirname(binary), 'bytebite-code-scripted-codex'),
    BYTEBITE_CODE_CODEX_SCENARIO: 'measure-stream',
    CODEX_HOME: join(root, 'store', 'codex-home')
  }
  await mkdir(env.CODEX_HOME, { mode: 0o700 })
  record.launchAt = Date.now()
  const child = spawn(binary, ['--acceptance-steps', program], { env, stdio: ['ignore', 'ignore', 'pipe'] })
  const exit = once(child, 'close')
  let stderr = ''
  child.stderr.setEncoding('utf8').on('data', (chunk) => {
    stderr = (stderr + chunk).slice(-4096)
  })
  const stop = monitor(record, counter, child.pid, binary)
  const timeout = setTimeout(() => child.kill('SIGTERM'), 245000)
  const hard = setTimeout(() => child.kill('SIGKILL'), 250000)
  try {
    const [code, signal] = await exit
    record.exit = { code, signal }
    record.events = await jsonLines(join(root, 'evidence', 'events.jsonl'))
    record.marks = record.events.filter((e) => e.op === 'mark')
    assert.equal(code, 0, stderr)
    assert.equal(record.events.at(-1)?.result, 'passed', stderr)
    assert.ok(record.marks.length && record.marks.every((m) => m.protocol === protocol))
  } finally {
    clearTimeout(timeout)
    clearTimeout(hard)
    await stop()
  }
}

export async function verifyPeer(root, record) {
  const events = await jsonLines(join(root, 'control', 'peer.jsonl'))
  const stages = ['turn-started', 'measure-stream-emitted', 'interrupt', 'terminal']
  record.peer = events.filter((e) => stages.includes(e.stage))
  assert.deepEqual(
    record.peer.map((e) => e.stage),
    stages,
    'one send, stream, Stop and terminal required'
  )
  assert.equal(record.peer[1].value.bytes, stream.totalBytes)
  assert.equal(record.peer[3].value, 'interrupted')
  assert.equal(new Set(record.peer.map((e) => e.pid)).size, 1)
  const request = events.filter((e) => e.stage === 'received' && e.value.method === 'turn/start')
  const sent = events.filter((e) => e.stage === 'sent')
  const deltas = sent.filter((e) => e.value.method === 'item/agentMessage/delta')
  assert.equal(deltas.length, 1 + stream.fragments)
  const { threadId, turnId } = deltas[0].value.params
  assert.ok(
    threadId &&
      turnId &&
      deltas.every(({ value }) => value.params.threadId === threadId && value.params.turnId === turnId)
  )
  assert.deepEqual(record.peer[2].value, { threadId, turnId }, 'Stop targeted the measured turn')
  const terminal = sent.filter((e) => e.value.method === 'turn/completed')
  assert.equal(terminal.length, 1)
  assert.equal(terminal[0].value.params.turn.id, turnId)
  assert.equal(terminal[0].value.params.turn.status, 'interrupted')
  record.fragments = deltas.length
  assert.equal(request.length, 1)
  assert.ok(request[0].value.params.input.some((i) => i.type === 'text' && i.text === prompt))
}
