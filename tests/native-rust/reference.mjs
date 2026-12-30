// Capture an isolated, real release UI, using the provider and host from
// the same verified acceptance stage. No story, preview or fixture route.
import assert from 'node:assert/strict'
import { mkdir, writeFile, realpath, readFile, readdir } from 'node:fs/promises'
import { join, basename, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { parseArgs } from 'node:util'
import { fileSha256, nativeExecutables, stageProcesses, cleanupStage } from '../../scripts/process-staging.mjs'
import { CodexApp, until } from '../native/codex-app.mjs'
import { busyWebdriverPorts, describeBusyPorts } from '../native/webdriver-ports.mjs'

import { initializeWorkspace, privateEnvironment } from './scratch.mjs'
import { pages, stream, partial, question, checkWelcome } from './screens.mjs'

const release = '8e353f04af16718bc9c9d6a9f10e8f950ee8b891'
const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    background: { type: 'boolean' },
    overlays: { type: 'boolean' },
    welcome: { type: 'boolean' },
    recovery: { type: 'string' },
    'check-stage': { type: 'boolean' }
  }
})
assert.ok(!(values.welcome && values.overlays), 'choose --welcome or --overlays')
assert.equal(positionals.length, 1, 'pass the directory containing the beta acceptance identity.json and bin/')
const stage = await realpath(positionals[0])
const identity = JSON.parse(await readFile(join(stage, 'identity.json'), 'utf8'))
assert.equal(identity.profile, 'release')
assert.equal(identity.source.commit, release)
assert.equal(identity.source.uncommittedFiles, 0)
assert.equal(identity.sourceChangedDuringBuild, false)
assert.equal(identity.frontend.VITE_BYTEBITE_CODE_ACCEPTANCE, '1')
assert.equal(identity.frontend.tauriConfig, 'apps/desktop/src-tauri/tauri.acceptance.conf.json')
assert.equal(identity.platform, process.platform)
assert.equal(identity.arch, process.arch)
const measured = identity.targetDirectory === 'target/measure'
const recovery = values.recovery === undefined ? undefined : await import('./beta-recovery.mjs')
if (recovery) {
  assert.ok(measured && ['darwin', 'win32'].includes(process.platform), 'use the measured beta stage on Mac or Windows')
  assert.ok(recovery.modes.includes(values.recovery), 'choose retry, retry-stored, quota-send or reconnect')
  assert.ok(!values.welcome && !values.overlays && !values.background && !values['check-stage'])
}
assert.ok(measured || identity.targetDirectory === 'target')
assert.deepEqual(identity.features['bytebite-code-desktop'], measured ? ['acceptance', 'measure'] : ['acceptance'])
// A copied stage may contain absolute paths from another account. Only read
// the named files under this stage. Recheck the copies just before launch.
const expected = new Map(identity.stage.binaries.map((record) => [basename(record.staged), record.sha256]))
const files = nativeExecutables('release').map((path) => basename(path))
assert.equal(identity.stage.binaries.length, files.length)
for (const file of files) {
  assert.ok(expected.has(file), 'missing staged executable: ' + file)
  assert.equal(await fileSha256(join(stage, 'bin', file)), expected.get(file), 'changed executable: ' + file)
}
if (values['check-stage']) {
  console.log(
    JSON.stringify({ release, measured, platform: process.platform, arch: process.arch, verified: files.length })
  )
  process.exit(0)
}
const busy = await busyWebdriverPorts()
if (busy.length) throw new Error(describeBusyPorts(busy))
const suffix = process.platform === 'win32' ? '.exe' : ''
const names = ['bytebite-code-desktop', 'bytebite-code-scripted-codex', 'bytebite-code-launcher']
// A machine-wide TEMP can point outside the interactive user's profile.
if (process.platform === 'win32') {
  const temp = join(process.env.LOCALAPPDATA, 'Temp')
  Object.assign(process.env, { TEMP: temp, TMP: temp })
}
const local = await stageProcesses(
  names.map((name) => join(stage, 'bin', name + suffix)),
  expected
)
const output = resolve('artifacts/native-rust/reference', new Date().toISOString().replaceAll(':', '-'))
const service = await import('@wdio/tauri-service')
const app = new CodexApp(service, join(local.bin, names[0] + suffix), local.root, 'trial', 'measure-stream')
const save = (name, data) => writeFile(join(output, name + '.json'), JSON.stringify(data, null, 2) + '\n')
const home = join(local.root, 'home')
const background = values.background ?? false
const overlays = values.overlays ?? false
let viewport

// WebDriver sizes the outer window on Windows. Measure the client area
// instead of assuming a particular frame thickness, DPI or window manager.
async function sizeViewport(width, height) {
  const browser = app.browser
  let outerWidth = width
  let outerHeight = height
  viewport = undefined
  for (let attempt = 0; attempt < 3; attempt++) {
    await browser.setWindowSize(outerWidth, outerHeight)
    await sleep(160)
    const [w, h] = await browser.execute(() => [innerWidth, innerHeight])
    if (w === width && h === height) {
      viewport = { width, height }
      return
    }
    assert.ok(w > 0 && h > 0, 'missing desktop viewport')
    outerWidth += width - w
    outerHeight += height - h
  }
  throw new Error(`Cannot obtain a ${width} × ${height} client area on this display`)
}

async function settleAnimations() {
  if (!background) return
  // An occluded WKWebView can freeze a dismissed menu above later pages.
  // Finish finite transitions only, without changing the DOM or its styles.
  await app.browser.execute(() => {
    for (const animation of document.getAnimations()) {
      if (Number.isFinite(animation.effect?.getComputedTiming().endTime) && animation.playbackRate !== 0)
        animation.finish()
    }
  })
  await sleep(130)
}

// A dismissed Radix portal may remain mounted with zero opacity in hidden
// WebKit. Count both open and still-painted layers, including submenus.
async function overlayState(name) {
  return app.browser.execute((name) => {
    const painted = (el) => {
      const box = el.getBoundingClientRect()
      if (
        !box.width ||
        !box.height ||
        box.right <= 0 ||
        box.bottom <= 0 ||
        box.left >= innerWidth ||
        box.top >= innerHeight
      )
        return false
      for (let node = el; node; node = node.parentElement) {
        const style = getComputedStyle(node)
        if (style.visibility !== 'visible' || Number(style.opacity) === 0) return false
      }
      return true
    }
    const layers = Array.from(document.querySelectorAll('[role="dialog"],[role="menu"],[role="tooltip"]')).filter(
      (el) => el.dataset.state === 'open' || painted(el)
    )
    const panel = layers[0]
    const count = layers.length
    if (
      !name ||
      count !== 1 ||
      !painted(panel) ||
      panel.dataset.state !== 'open' ||
      Number(getComputedStyle(panel).opacity) !== 1
    )
      return { count }
    const { x, y, width, height } = panel.getBoundingClientRect()
    if (!panel.contains(document.elementFromPoint(x + width / 2, y + height / 2))) return { count }
    const has = (query) => Array.from(panel.querySelectorAll(query)).some(painted)
    const text = panel.innerText
    const matches = {
      'menu-permissions': text.includes('Ask') && has('[role="menuitemradio"][aria-checked="true"]'),
      'menu-project':
        has('input[placeholder="Search projects"]') &&
        text.includes('Add project') &&
        text.includes('Without a project'),
      'menu-workspace': text.includes('Current checkout') && text.includes('main'),
      'menu-awake':
        text.includes('Keep computer awake') &&
        text.includes('Allow normal system sleep behavior') &&
        has('[role="menuitemradio"][aria-checked="true"]'),
      'menu-model':
        has('input[placeholder="Search models"],button[aria-label^="Change model, "]') && text.includes('Codex'),
      'menu-environment': text.includes('This computer') && text.includes('Devices'),
      'menu-updates': text.includes('Provider updates') && has('button[aria-label="Refresh provider updates"]'),
      'menu-usage': text.includes('Lowest remaining') && text.includes('Codex'),
      'menu-resources': text.includes('Resources'),
      'menu-search': has('input[placeholder^="Search sessions"]') && text.includes('New session'),
      'session-detail': panel.getAttribute('aria-label') === 'Session details' && text.includes('Environment'),
      'session-actions': text.includes('Rename') && text.includes('Copy session ID')
    }
    if (!matches[name]) return { count }
    // Never run a network update check to populate an isolated reference.
    let blocked = null
    if (name === 'menu-updates' && !text.includes('Codex'))
      blocked = 'No provider rows in initial view; refresh not requested'
    if (name === 'menu-resources' && !has('li') && !text.includes('No session is running a provider process.'))
      blocked = text.includes('Could not read') ? 'Resource read failed' : 'No resource sample'
    return { count, matched: true, blocked }
  }, name)
}

let welcome
async function capture(name, menu = false) {
  await sleep(background ? 1000 : 480)
  const browser = app.browser
  await settleAnimations()
  const page = await browser.execute(() => {
    const box = (node) => {
      const { x, y, width, height } = node.getBoundingClientRect()
      if (!width || !height) return null
      const style = getComputedStyle(node)
      const { color, backgroundColor, fontFamily, fontSize, fontWeight, lineHeight, borderRadius, opacity } = style
      return {
        tag: node.tagName,
        slot: node.dataset.slot,
        role: node.getAttribute('role'),
        label: node.getAttribute('aria-label') || node.title || node.placeholder || node.innerText?.slice(0, 90),
        x,
        y,
        width,
        height,
        color,
        backgroundColor,
        fontFamily,
        fontSize,
        fontWeight,
        lineHeight,
        borderRadius,
        opacity
      }
    }
    return {
      visible: !document.hidden,
      active: document.hasFocus(),
      width: innerWidth,
      height: innerHeight,
      scale: devicePixelRatio,
      dark: document.documentElement.classList.contains('dark'),
      boxes: Array.from(
        document.querySelectorAll('nav,aside,main,header,h1,h2,h3,textarea,button,[role],[data-slot]'),
        box
      ).filter(Boolean),
      text: document.body.innerText.slice(0, 8192)
    }
  })
  if (viewport && name !== 'error') {
    assert.equal(page.width, viewport.width, 'client width changed before ' + name)
    assert.equal(page.height, viewport.height, 'client height changed before ' + name)
  }
  const image = await browser.takeScreenshot()
  if (name === 'welcome') welcome = image
  if (menu) {
    page.overlay = await overlayState(name)
    assert.ok(page.overlay.matched, name + ' lost its visible content during capture')
    assert.ok(image !== welcome, name + ' screenshot duplicates welcome')
    if (page.overlay.blocked) console.warn(name, 'blocked:', page.overlay.blocked)
  }
  await writeFile(join(output, name + '.png'), Buffer.from(image, 'base64'))
  await save(name, page)
  console.log(name, page.width, page.height, page.active, page.visible)
}

async function run() {
  await mkdir(output, { recursive: true })
  await mkdir(home, { mode: 0o700 })
  await mkdir(app.control, { recursive: true })
  app.workspace = join(local.root, 'trial', 'workspace')
  await mkdir(join(local.root, 'template'))
  const env = await privateEnvironment(home, local.temporary)
  // Tauri resolves the Windows known folder even with a private LOCALAPPDATA.
  // Pin WebView2 itself to the staged copy before starting the embedded driver.
  if (process.platform === 'win32') env.WEBVIEW2_USER_DATA_FOLDER = join(home, 'webview2')
  // The embedded driver inherits the process environment as well as its
  // explicit launch options. Remove the originals from this runner only.
  for (const key of Object.keys(process.env)) if (!Object.hasOwn(env, key)) delete process.env[key]
  Object.assign(process.env, env)
  await initializeWorkspace(local.root, app.workspace, env)
  const spec = values.recovery === 'reconnect' ? recovery.RECONNECT_STREAM : stream
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(spec))
  await writeFile(join(app.control, 'interrupt-terminal'), 'ready\n')
  app.environment = { BYTEBITE_CODE_ACCEPTANCE_BACKGROUND: background ? '1' : '0' }
  if (recovery) await recovery.prepareRecovery(app, values.recovery)
  console.log(output)
  await save('build', {
    release,
    identity,
    question,
    stream: spec,
    recovery: values.recovery,
    background,
    overlays,
    welcomeOnly: !!values.welcome,
    finishFiniteAnimations: background
  })
  await app.open()
  const browser = app.browser
  const button = (label) => browser.$('button[aria-label="' + label + '"]')
  await sizeViewport(1280, 850)
  const editor = browser.$('textarea[aria-label="Message"]')
  await editor.waitForExist({ timeout: 15000 })
  if (env.WEBVIEW2_USER_DATA_FOLDER) {
    assert.ok((await readdir(env.WEBVIEW2_USER_DATA_FOLDER)).length, 'empty private WebView2 profile')
  }
  await until(
    async () => (await app.records()).some((e) => e.direction === 'out' && e.message.method === 'initialized'),
    'scripted peer initialization'
  )
  if (recovery) {
    checkWelcome(await app.records())
    return recovery.runRecovery(app, values.recovery, home, save)
  }
  if (!background && process.platform === 'darwin' && !(await browser.execute(() => document.hasFocus()))) {
    const { yieldMeasurementFocus } = await import('../native/measurement-window-phases.mjs')
    const { host } = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    await yieldMeasurementFocus(local.root, host, app.binary)
    await until(() => browser.execute(() => document.hasFocus()), 'focused beta window', 5000)
  }
  await capture('welcome')
  if (values.welcome) {
    await app.close()
    checkWelcome(await app.records())
    await save('startup', { scriptedPeer: true, privateWebView2: process.platform === 'win32', providerDispatches: 0 })
    return
  }
  const openMenu = async (prefix, snapshot) => {
    assert.equal((await overlayState(null)).count, 0, 'unexpected layer before ' + snapshot)
    const selector = prefix ? 'button[aria-label^="' + prefix + '"]' : '[data-slot="headline-project"]'
    const target = browser.$(selector)
    await target.waitForExist({ timeout: 8000 })
    if (prefix === 'Session actions:') {
      // The tab trigger appears on hover. Retain its keyboard activation path.
      await browser.execute((selector) => {
        const triggers = document.querySelectorAll(selector)
        const trigger = triggers[triggers.length - 1]
        trigger.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true })
        )
      }, selector)
    } else {
      await target.waitForDisplayed({ timeout: 8000 })
      const dropdown = (await target.getAttribute('aria-haspopup')) === 'menu'
      await target.click()
      // WebKit can focus a dropdown without opening it. Follow the pinned
      // native work-modes and keep-awake tests using real driver input.
      if (dropdown && !(await browser.$('[role="menu"][data-state="open"]').isExisting())) {
        await browser.keys('ArrowDown')
      }
    }
    const deadline = Date.now() + 4500
    await until(
      async () => {
        await settleAnimations()
        const state = await overlayState(snapshot)
        return state.matched && (!state.blocked || snapshot !== 'menu-resources' || Date.now() >= deadline)
      },
      snapshot + ' alone with visible target content',
      8000
    )
    await capture(snapshot, true)
    // A tooltip can consume the first Escape. Never send an extra Escape
    // to the editor once all layers have closed.
    for (let i = 0; i < 3; i++) {
      if (!(await overlayState(null)).count) break
      await browser.keys('Escape')
      await sleep(250)
      await settleAnimations()
    }
    assert.equal((await overlayState(null)).count, 0, snapshot + ' did not close')
  }
  if (overlays) {
    for (const [prefix, id] of [
      ['Permissions:', 'permissions'],
      ['Model and options', 'model'],
      [null, 'project'],
      ['Workspace', 'workspace'],
      ['Environment,', 'environment'],
      ['Provider updates', 'updates'],
      ['Usage', 'usage'],
      ['Resource usage', 'resources'],
      ['Keep computer awake', 'awake'],
      ['Search sessions', 'search']
    ])
      await openMenu(prefix, 'menu-' + id)
  }
  await editor.setValue(question)
  await capture('typed')
  await browser.keys('Enter')
  await until(
    async () => (await app.state()) === 'working' && (await app.text()).includes(partial),
    'streaming response'
  )
  await capture('working')
  await button('Stop the agent').click()
  await until(async () => (await app.state()) === 'interrupted', 'interrupted response')
  await capture('interrupted')
  if (overlays) {
    await openMenu('Session details', 'session-detail')
    await openMenu('Session actions:', 'session-actions')
    await button('Show side panel').click()
    await capture('inspector')
    await button('Hide side panel').click()
    await button('Activity view').click()
    await capture('activity')
    await button('Projects view').click()
  }
  await button('Settings').click()
  const menu = browser.$('aside[aria-label="Settings pages"]')
  await menu.waitForExist()
  for (const label of pages) {
    await menu.$('button=' + label).click()
    await browser.$('h1=' + label).waitForExist({ timeout: 5000 })
    await capture('settings-' + label.toLowerCase().replaceAll(' ', '-'))
  }
  await button('Close settings').click()
  await sizeViewport(960, 700)
  await capture('narrow')
  if (overlays) {
    await sizeViewport(1280, 850)
    await browser.$('button=Extensions').click()
    await capture('extensions')
  }
}

try {
  await run()
} catch (error) {
  if (app.browser) await capture('error').catch(() => {})
  throw error
} finally {
  try {
    await app.close()
  } finally {
    if (app.browser) await service.cleanupWdioSession(app.browser).catch(() => {})
    await cleanupStage(local)
  }
}
