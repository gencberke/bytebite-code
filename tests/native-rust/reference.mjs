// Capture an isolated, real release UI, using the provider and host from
// the same verified acceptance stage. No story, preview or fixture route.
import assert from 'node:assert/strict'
import { mkdir, writeFile, realpath } from 'node:fs/promises'
import { join, basename, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { execFileSync } from 'node:child_process'
import { readMeasureStage } from '../../scripts/measurement-arguments.mjs'
import { stageProcesses, cleanupStage } from '../../scripts/process-staging.mjs'
import { CodexApp, until } from '../native/codex-app.mjs'
import { busyWebdriverPorts, describeBusyPorts } from '../native/webdriver-ports.mjs'

import { pages, stream } from './screens.mjs'

const release = '8e353f04af16718bc9c9d6a9f10e8f950ee8b891'
const stage = await realpath(process.argv[2])
const { identity } = await readMeasureStage(stage)
assert.equal(identity.source.commit, release)
assert.equal(identity.source.uncommittedFiles, 0)
assert.equal(identity.sourceChangedDuringBuild, false)
assert.equal(identity.frontend.VITE_BYTEBITE_CODE_ACCEPTANCE, '1')
assert.equal(identity.platform, process.platform)
assert.ok(identity.features['bytebite-code-desktop'].includes('acceptance'))
const busy = await busyWebdriverPorts()
if (busy.length) throw new Error(describeBusyPorts(busy))
const expected = new Map(identity.stage.binaries.map((record) => [basename(record.staged), record.sha256]))
const suffix = process.platform === 'win32' ? '.exe' : ''
const names = ['bytebite-code-desktop', 'bytebite-code-scripted-codex', 'bytebite-code-launcher']
const local = await stageProcesses(
  names.map((name) => join(stage, 'bin', name + suffix)),
  expected
)
const output = resolve('artifacts/native-rust/reference', new Date().toISOString().replaceAll(':', '-'))
const service = await import('@wdio/tauri-service')
const app = new CodexApp(service, join(local.bin, names[0] + suffix), local.root, 'trial', 'measure-stream')
const save = (name, data) => writeFile(join(output, name + '.json'), JSON.stringify(data, null, 2) + '\n')
const home = join(local.root, 'home')
const background = process.argv.includes('--background')
const overlays = process.argv.includes('--overlays')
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

async function capture(name) {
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
  await save(name, page)
  console.log(name, page.width, page.height, page.active, page.visible)
  await browser.saveScreenshot(join(output, name + '.png'))
}

try {
  await mkdir(output, { recursive: true })
  await mkdir(home, { mode: 0o700 })
  await mkdir(app.control, { recursive: true })
  app.workspace = join(local.root, 'trial', 'workspace')
  await mkdir(join(app.workspace, '.codex'), { recursive: true })
  execFileSync('git', ['init', '-q', '-b', 'main', app.workspace])
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(stream))
  await writeFile(join(app.control, 'interrupt-terminal'), 'ready\n')
  for (const key of Object.keys(process.env)) {
    if (key.startsWith('BYTEBITE_CODE_') || key.startsWith('CODEX_')) delete process.env[key]
  }
  Object.assign(process.env, { HOME: home, CFFIXED_USER_HOME: home, TMPDIR: local.temporary + '/' })
  app.environment = { BYTEBITE_CODE_ACCEPTANCE_BACKGROUND: background ? '1' : '0' }
  console.log(output)
  await save('build', { release, identity, background, overlays, finishFiniteAnimations: background })
  await app.open()
  const browser = app.browser
  const button = (label) => browser.$('button[aria-label="' + label + '"]')
  await browser.setWindowSize(1280, 850)
  const editor = browser.$('textarea[aria-label="Message"]')
  await editor.waitForExist({ timeout: 15000 })
  await capture('welcome')
  const openMenu = async (prefix, snapshot) => {
    const target = browser.$('button[aria-label^="' + prefix + '"]')
    if (prefix === 'Session actions:') {
      // The tab's menu trigger is normally revealed on hover. Activate it
      // directly and verify that the application mounted a menu.
      await browser.execute(() => {
        const triggers = document.querySelectorAll('button[aria-label^="Session actions:"]')
        triggers[triggers.length - 1].dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true })
        )
      })
      await browser.$('[role="menu"]').waitForExist({ timeout: 4000 })
    } else {
      await target.waitForDisplayed({ timeout: 8000 })
      await target.click()
    }
    await capture(snapshot)
    await browser.keys('Escape')
    await sleep(250)
    await settleAnimations()
  }
  if (overlays) {
    for (const [prefix, id] of [
      ['Permissions:', 'permissions'],
      ['Model and options', 'model'],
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
  await editor.setValue('Acceptance flow')
  await capture('typed')
  await browser.keys('Enter')
  await until(
    async () => (await app.state()) === 'working' && (await app.text()).includes('Codex peer is working.'),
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
  await browser.setWindowSize(960, 700)
  await capture('narrow')
  if (overlays) {
    await browser.setWindowSize(1280, 850)
    await browser.$('button=Extensions').click()
    await capture('extensions')
  }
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
