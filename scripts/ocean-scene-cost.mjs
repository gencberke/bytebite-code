// Measures what the ocean scene (GEN-271, prototype) costs while it is on screen, in headless
// Chrome: how busy the page's main thread is and how much processor time the page and the GPU
// process take, for the still scene and the moving one.
//
//   node scripts/ocean-scene-cost.mjs [--origin http://127.0.0.1:5179] [--seconds 20] [--scale 2]
//
// It needs a running Vite server for apps/desktop. Chrome is not the native webview: these numbers
// show the design's order of magnitude, not what the app costs in WKWebView.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const option = (name, fallback) => {
  const index = process.argv.indexOf(`--${name}`)
  return index === -1 ? fallback : process.argv[index + 1]
}
const origin = option('origin', 'http://127.0.0.1:5179')
const seconds = Number(option('seconds', '20'))
const scale = Number(option('scale', '2'))
const chromePath = option('chrome', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
const STATES = ['still', 'moving', 'behindNewSession', 'behindNewSessionMoving']

if (!existsSync(chromePath)) throw new Error(`Chrome not found at ${chromePath}. Pass --chrome <path>.`)

function connect(url) {
  const socket = new WebSocket(url)
  const pending = new Map()
  let nextId = 0
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data)
    const waiter = pending.get(message.id)
    if (!waiter) return
    pending.delete(message.id)
    if (message.error) waiter.reject(new Error(`${waiter.method}: ${message.error.message}`))
    else waiter.resolve(message.result)
  })
  const opened = new Promise((done, fail) => {
    socket.addEventListener('open', done, { once: true })
    socket.addEventListener('error', () => fail(new Error('Could not reach Chrome')), { once: true })
  })
  return {
    opened,
    send: (method, params = {}, sessionId) =>
      new Promise((resolveCall, reject) => {
        const id = ++nextId
        pending.set(id, { resolve: resolveCall, reject, method })
        socket.send(JSON.stringify({ id, method, params, sessionId }))
      }),
    close: () => socket.close()
  }
}

const sleep = (ms) => new Promise((done) => setTimeout(done, ms))

async function waitFor(check, what, timeout = 15_000) {
  const deadline = Date.now() + timeout
  for (;;) {
    const value = await check()
    if (value) return value
    if (Date.now() > deadline) throw new Error(`Timed out waiting for ${what}`)
    await sleep(40)
  }
}

const profile = mkdtempSync(join(tmpdir(), 'sphyrna-ocean-cost-'))
const port = 9300 + Math.floor(Math.random() * 400)
const chrome = spawn(
  chromePath,
  ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, '--no-first-run', 'about:blank'],
  { stdio: 'ignore' }
)

try {
  const version = await waitFor(
    () =>
      fetch(`http://127.0.0.1:${port}/json/version`)
        .then((response) => response.json())
        .catch(() => undefined),
    'Chrome to start'
  )
  const browser = connect(version.webSocketDebuggerUrl)
  await browser.opened
  const { targetId } = await browser.send('Target.createTarget', { url: 'about:blank' })
  const { sessionId } = await browser.send('Target.attachToTarget', { targetId, flatten: true })
  const page = (method, params) => browser.send(method, params, sessionId)
  const evaluate = async (expression) =>
    (await page('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })).result.value
  await page('Page.enable')
  await page('Runtime.enable')
  await page('Performance.enable')
  await page('Emulation.setDeviceMetricsOverride', {
    width: 1280,
    height: 850,
    deviceScaleFactor: scale,
    mobile: false
  })

  const { gpu } = await browser.send('SystemInfo.getInfo')
  console.log(
    `GPU: ${gpu.devices[0]?.deviceString ?? 'unknown'} · ${version.Browser} · scale ${scale} · ${seconds} s a state`
  )

  /** Seconds of main-thread work so far, and processor seconds of each kind of process. */
  const reading = async () => {
    const { metrics } = await page('Performance.getMetrics')
    const metric = (name) => metrics.find((entry) => entry.name === name)?.value ?? 0
    const { processInfo } = await browser.send('SystemInfo.getProcessInfo')
    const processor = (type) =>
      processInfo.filter((process) => process.type === type).reduce((sum, process) => sum + process.cpuTime, 0)
    return {
      task: metric('TaskDuration'),
      script: metric('ScriptDuration'),
      heap: metric('JSHeapUsedSize'),
      renderer: processor('renderer'),
      gpu: processor('GPU')
    }
  }
  const frames = () =>
    evaluate(
      `Number(/frame (\\d+)/.exec(document.querySelector('[data-slot=ocean-readout]')?.textContent ?? '')?.[1] ?? 0)`
    )

  for (const state of STATES) {
    await page('Page.navigate', {
      url: `${origin}/fixtures.html?file=components/brand/ocean-scene&state=${state}&theme=dark&bare=1`
    })
    await waitFor(() => evaluate(`Boolean(document.querySelector('[data-slot=ocean-scene]'))`), `state ${state}`)
    await sleep(3000)
    const [before, framesBefore] = [await reading(), await frames()]
    await sleep(seconds * 1000)
    const [after, framesAfter] = [await reading(), await frames()]
    const share = (key) => `${((100 * (after[key] - before[key])) / seconds).toFixed(2)}%`
    console.log(
      [
        state.padEnd(24),
        `frames/s ${((framesAfter - framesBefore) / seconds).toFixed(1).padStart(5)}`,
        `main thread ${share('task').padStart(6)}`,
        `script ${share('script').padStart(6)}`,
        `page process ${share('renderer').padStart(6)}`,
        `GPU process ${share('gpu').padStart(6)}`,
        `heap ${((after.heap - before.heap) / 1024).toFixed(0).padStart(5)} KB`
      ].join(' · ')
    )
  }
  browser.close()
} finally {
  chrome.kill()
  await sleep(200)
  rmSync(profile, { recursive: true, force: true })
}
