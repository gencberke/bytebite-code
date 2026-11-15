// Captures every fixture state and the mock app's stages in headless Chrome, in light and dark,
// so a UI change can be judged from before/after pictures instead of from its diff
// (docs/design/STYLEGUIDE.md, "Verifying UI work").
//
//   node scripts/ui-capture.mjs --out artifacts/ui-capture/before
//   node scripts/ui-capture.mjs --out artifacts/ui-capture/after --only session-list
//   node scripts/ui-capture.mjs --out artifacts/ui-capture/themes --palettes neutral,warm,cool
//
// It needs a running Vite server for apps/desktop (`--origin`, default http://127.0.0.1:5179).
// Chrome is not the native webview: these pictures compare a design with itself across a
// change. They are not parity evidence for the connected app (docs/workflows/ui-parity.md).
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, relative, resolve } from 'node:path'

const option = (name, fallback) => {
  const index = process.argv.indexOf(`--${name}`)
  return index === -1 ? fallback : process.argv[index + 1]
}
const origin = option('origin', 'http://127.0.0.1:5179')
const out = resolve(option('out', 'artifacts/ui-capture/latest'))
const only = option('only')
const themes = option('themes', 'light,dark').split(',')
// Color themes (main.css, data-palette). Neutral keeps the plain `<state>.<theme>` names.
const palettes = option('palettes', 'neutral').split(',')
const variants = palettes.flatMap((palette) =>
  themes.map((theme) => ({
    suffix: palette === 'neutral' ? theme : `${palette}.${theme}`,
    query: `theme=${theme}${palette === 'neutral' ? '' : `&palette=${palette}`}`
  }))
)
const scale = Number(option('scale', '2'))
const chromePath = option('chrome', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome')
const WINDOW = { width: 1280, height: 850 }
const MARGIN = 12
const mockStages = ['launch', 'working', 'approval', 'question', 'finalizing', 'settled']

if (!existsSync(chromePath)) throw new Error(`Chrome not found at ${chromePath}. Pass --chrome <path>.`)

const source = resolve('apps/desktop/src')
const walk = (directory) =>
  readdirSync(directory, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(join(directory, entry.name)) : [join(directory, entry.name)]
  )
const fixtureIds = walk(source)
  .filter((file) => file.endsWith('.fixture.tsx'))
  .map((file) => relative(source, file).replace(/\.fixture\.tsx$/, ''))
  .sort()
  .filter((id) => !only || `fixtures/${id}`.includes(only))
const windows = mockStages
  .flatMap((stage) =>
    themes.map((theme) => ({
      name: `app/${stage}.${theme}`,
      url: `${origin}/mock.html?scenario=m1&stage=${stage}&profile=ready&theme=${theme}&motion=reduced&checks=ready`
    }))
  )
  .filter((job) => !only || job.name.includes(only))

/** A minimal Chrome DevTools Protocol client over the browser's WebSocket. */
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

// The gallery's own list and scroll container are not part of the design: lay the page out
// at its natural height, then report the state's frame together with anything it floats
// (menus, popovers, dialogs), so an open menu is in the picture too.
const measureState = `(async () => {
  await document.fonts.ready
  const nav = document.querySelector('nav')
  if (nav) nav.style.display = 'none'
  const main = document.querySelector('main')
  main.style.overflow = 'visible'
  main.parentElement.style.height = 'auto'
  document.body.style.height = 'auto'
  document.body.style.overflow = 'visible'
  // Hiding the gallery's own chrome moves the frame; let open menus and popovers follow it.
  window.dispatchEvent(new Event('resize'))
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
  await new Promise((done) => setTimeout(done, 60))
  const frame = document.querySelector('main section > div')
  if (!frame) return null
  const floating = [...document.querySelectorAll('[data-radix-popper-content-wrapper] > *, [role="dialog"], [role="alertdialog"]')]
  const boxes = [frame, ...floating]
    .map((element) => element.getBoundingClientRect())
    .filter((box) => box.width > 0 && box.height > 0)
  const left = Math.min(...boxes.map((box) => box.left))
  const top = Math.min(...boxes.map((box) => box.top))
  const right = Math.max(...boxes.map((box) => box.right))
  const bottom = Math.max(...boxes.map((box) => box.bottom))
  return { left: left + scrollX, top: top + scrollY, right: right + scrollX, bottom: bottom + scrollY }
})()`

const profile = mkdtempSync(join(tmpdir(), 'sphyrna-ui-capture-'))
const port = 9300 + Math.floor(Math.random() * 400)
const chrome = spawn(
  chromePath,
  [
    '--headless=new',
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${profile}`,
    '--hide-scrollbars',
    '--no-first-run',
    '--no-default-browser-check',
    'about:blank'
  ],
  { stdio: 'ignore' }
)

const captured = []
let failed = 0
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
  await page('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] })
  const viewport = (width, height) =>
    page('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: false })
  const fixtureReady = () => evaluate(`document.querySelector('main')?.dataset.fixtureState === 'ready'`)
  const save = async (name, clip) => {
    const file = join(out, `${name}.png`)
    mkdirSync(dirname(file), { recursive: true })
    const { data } = await page('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: Boolean(clip),
      ...(clip ? { clip: { ...clip, scale: 1 } } : {})
    })
    writeFileSync(file, Buffer.from(data, 'base64'))
    captured.push(name)
    process.stdout.write(`\r${String(captured.length).padStart(4)} ${name.padEnd(90)}`)
  }
  const attempt = async (name, run) => {
    try {
      await run()
    } catch (error) {
      failed += 1
      process.stdout.write(`\n${name}: ${error.message}\n`)
    }
  }

  await viewport(WINDOW.width, WINDOW.height)
  for (const id of fixtureIds) {
    const file = `${origin}/fixtures.html?file=${id}&motion=reduced`
    let states = []
    await attempt(id, async () => {
      await page('Page.navigate', { url: `${file}&theme=light` })
      await waitFor(fixtureReady, `fixture file ${id}`)
      states = await evaluate(
        `[...document.querySelectorAll('main section > h2')].map((heading) => heading.textContent)`
      )
    })
    for (const state of states) {
      for (const variant of variants) {
        const name = `fixtures/${id.replaceAll('/', '--')}/${state}.${variant.suffix}`
        await attempt(name, async () => {
          await viewport(WINDOW.width, WINDOW.height)
          await page('Page.navigate', { url: `${file}&state=${state}&${variant.query}` })
          await waitFor(fixtureReady, name)
          // Let menus, popovers and first paints settle before measuring.
          await sleep(180)
          const box = await waitFor(() => evaluate(measureState), `${name} frame`)
          const clip = {
            x: Math.max(0, Math.floor(box.left - MARGIN)),
            y: Math.max(0, Math.floor(box.top - MARGIN)),
            width: Math.ceil(box.right - box.left + MARGIN * 2),
            height: Math.ceil(box.bottom - box.top + MARGIN * 2)
          }
          await save(name, clip)
        })
      }
    }
  }
  for (const job of windows) {
    await attempt(job.name, async () => {
      await viewport(WINDOW.width, WINDOW.height)
      await page('Page.navigate', { url: job.url })
      await waitFor(() => evaluate(`Boolean(document.querySelector('[data-slot="app-shell"]'))`), job.name)
      await evaluate(`document.fonts.ready.then(() => true)`)
      await sleep(900)
      await save(job.name)
    })
  }
  mkdirSync(out, { recursive: true })
  writeFileSync(join(out, 'index.json'), JSON.stringify({ origin, scale, themes, palettes, captured }, null, 2))
  process.stdout.write(`\n${captured.length} captured, ${failed} failed. ${out}\n`)
  browser.close()
} finally {
  chrome.kill()
  await sleep(200)
  rmSync(profile, { recursive: true, force: true })
}
process.exit(failed ? 1 : 0)
