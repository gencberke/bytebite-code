import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { hostPid } from './app-quit.mjs'
import { ClaudeApp } from './claude-app.mjs'
import { alive, until } from './codex-app.mjs'
import { hostWindow, pageWindow } from './window-visibility.mjs'

// GEN-44 KA2 and RU3 on the assembled app, with the scripted Claude peer's `approval` scenario:
// its Turn waits for an approval, so a Session is working (and its runtime alive) for as long as
// the case needs. Only the peer is scripted. `pmset -g assertions` supports the cup's visible
// state and never replaces it.

const run = promisify(execFile)
const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`

export class StatusBarApp extends ClaudeApp {
  constructor(service, binary, run, id) {
    super(service, binary, run, id, 'approval')
  }
}

const cup = (app) => app.browser.$('button[aria-label^="Keep computer awake"]')
const cupLabel = (app) => cup(app).getAttribute('aria-label')
const menu = (app) => app.browser.$('[role="menu"][data-state="open"]')

/** This host's Keep awake assertions as `pmset -g assertions` lists them. */
async function assertions(app, pid) {
  const { stdout } = await run('/usr/bin/pmset', ['-g', 'assertions'])
  return stdout
    .split('\n')
    .filter((line) => line.includes(`pid ${pid}(`) && line.includes('ByteBite Code keeps this Mac awake'))
    .map((line) => line.trim())
}

async function cupReads(app, status) {
  await until(async () => (await cupLabel(app)) === `Keep computer awake, ${status}`, `the cup reads ${status}`, 20000)
}

/** Opens the cup's menu the way a keyboard user does when the click only focuses it. */
async function openCup(app) {
  await cup(app).click()
  if (!(await menu(app).isExisting())) await app.browser.keys('ArrowDown')
  await menu(app).waitForDisplayed()
}

async function pick(app, mode) {
  await openCup(app)
  await app.browser.$(`//*[@role="menuitemradio"][.//span[normalize-space(.)="${mode}"]]`).click()
  await menu(app)
    .waitForDisplayed({ reverse: true })
    .catch(() => {})
}

/** Waits for the scripted Turn to ask for its approval: the Session works until it is answered. */
async function workingTurn(app) {
  await app.setup()
  await app.send('Write approved.txt in the workspace.')
  await app.browser.$('[aria-label="Approval request"]').waitForDisplayed({ timeout: 30000 })
  return app.browser.$('[data-session-id]').getAttribute('data-session-id')
}

export async function keepAwakeStates(app, { shot }) {
  const observed = {}
  app.result.observations = observed
  const pid = await hostPid(app.control)
  const listed = async (name) => {
    const lines = await assertions(app, pid)
    return name ? lines.filter((line) => line.includes(`(${name})`)) : lines
  }

  // A fresh store is Off: nothing is held.
  await cupReads(app, 'Off · Inactive')
  assert.deepEqual(await listed(), [], 'Off holds no assertion')

  // Agent: held while a Turn works, released when it settles.
  await pick(app, 'Agent')
  await cupReads(app, 'Agent · Inactive')
  assert.deepEqual(await listed(), [], 'Agent holds nothing while no Session works')
  await workingTurn(app)
  await cupReads(app, 'Agent · Active')
  observed.agentWorking = await until(async () => {
    const lines = await listed('Agent')
    return lines.length === 1 && lines
  }, 'pmset lists the Agent assertion while the Turn works')
  await shot(app, 'keep-awake-active')
  await openCup(app)
  observed.menuWorking = await menu(app).getText()
  await shot(app, 'keep-awake-menu', { keepFocus: true })
  await app.browser.keys('Escape')
  await menu(app).waitForDisplayed({ reverse: true })
  await app.choose('Allow once')
  await until(async () => (await app.state()) === 'completed', 'the Turn settles', 20000)
  await cupReads(app, 'Agent · Inactive')
  await until(async () => (await listed()).length === 0, 'the Turn settled and the assertion is released')

  // On holds without work and while the window is closed; Off releases.
  await pick(app, 'On')
  await cupReads(app, 'On · Active')
  observed.on = await until(async () => {
    const lines = await listed('On')
    return lines.length === 1 && lines
  }, 'pmset lists the On assertion')
  const host = await hostWindow(app.control)
  observed.accessibility = host.accessibility
  if (host.accessibility) {
    const close = await hostWindow(app.control, 'close')
    assert.equal(close.requested.close, true, 'the close button was pressed')
    await until(async () => (await pageWindow(app.browser)).visibility === 'hidden', 'the closed window reports hidden')
    observed.closedWindow = { running: alive(pid), assertions: await listed('On') }
    assert.equal(observed.closedWindow.assertions.length, 1, 'still held with the window closed')
    await hostWindow(app.control, 'reopen')
    await until(async () => (await pageWindow(app.browser)).visibility === 'visible', 'the Dock shows the window again')
  } else {
    observed.closedWindow = 'not exercised: the runner has no Accessibility access to press the close button'
  }
  await pick(app, 'Off')
  await cupReads(app, 'Off · Inactive')
  await until(async () => (await listed()).length === 0, 'Off releases')

  // Quit releases: hold On, then quit through the host's shutdown path.
  await pick(app, 'On')
  await cupReads(app, 'On · Active')
  assert.equal((await listed('On')).length, 1)
  await app.close()
  observed.afterQuit = { hostAlive: alive(pid), assertions: await listed() }
  assert.deepEqual(observed.afterQuit.assertions, [], 'no assertion remains after Quit')

  // The next launch reads the saved On and holds it again, under the new process.
  await app.open()
  const relaunched = await hostPid(app.control)
  await cupReads(app, 'On · Active')
  observed.afterRelaunch = await until(async () => {
    const lines = (await assertions(app, relaunched)).filter((line) => line.includes('(On)'))
    return lines.length === 1 && lines
  }, 'the relaunch holds the saved On')
  await pick(app, 'Off')
  await cupReads(app, 'Off · Inactive')
}

/** The open popover's text, read from the page, or null when it is closed. */
const popoverText = (app) =>
  app.browser.execute(
    () =>
      document.querySelector('[data-slot="popover-content"][data-state="open"]')?.textContent?.replace(/\s+/g, ' ') ??
      null
  )
const resources = (app) => app.browser.$('button[aria-label^="Resource usage"]')
const firstSample = 'CPU shows after the next reading.'

/**
 * Records, in the page, every text the open resource popover shows and every visibility change,
 * read-only: a new watch starts a new generation whose first sample has no CPU, so that note
 * reappearing after the popover reopens or the window shows again means sampling had stopped.
 */
const record = (app) =>
  app.browser.execute(() => {
    const log = (window.__resourceLog = { texts: [], visibility: [] })
    const read = () => {
      const text = document.querySelector('[data-slot="popover-content"][data-state="open"]')?.textContent
      if (text && text !== log.texts.at(-1)?.text) log.texts.push({ at: performance.now(), text })
    }
    window.__resourceObserver?.disconnect()
    window.__resourceObserver = new MutationObserver(read)
    window.__resourceObserver.observe(document.body, { subtree: true, childList: true, characterData: true })
    document.addEventListener('visibilitychange', () =>
      log.visibility.push({ at: performance.now(), state: document.visibilityState })
    )
    read()
  })
const recorded = (app) => app.browser.execute(() => window.__resourceLog)

async function openResources(app) {
  await resources(app).click()
  await app.browser.$('[data-slot="popover-content"][data-state="open"]').waitForDisplayed()
}

export async function resourceStates(app, { shot }) {
  const observed = {}
  app.result.observations = observed
  const { browser } = app
  const id = await workingTurn(app)
  const title = await browser.$(`[data-session-row-id="${id}"]`).getText()
  observed.session = { id, title }

  // The first sample has memory and no CPU; the next one adds CPU.
  await record(app)
  await openResources(app)
  await until(async () => (await popoverText(app))?.includes(firstSample), 'the first sample shows memory', 10000)
  await shot(app, 'resources-first-sample', { keepFocus: true })
  observed.firstSampleAfterShot = await popoverText(app)
  const firstCaptured = observed.firstSampleAfterShot?.includes(firstSample)
  observed.firstSampleCaptured = firstCaptured
  const row = () => browser.$('[data-slot="popover-content"][data-state="open"] ul li button')
  await row().waitForDisplayed()
  await until(async () => !(await popoverText(app)).includes(firstSample), 'the next sample adds CPU', 20000)
  observed.measured = await popoverText(app)
  observed.rowText = await row().getText()
  assert.match(observed.rowText, /%/, 'the Session row shows CPU')
  assert.match(observed.rowText, /[KMG]B/, 'and memory')
  observed.windowNote = observed.measured.includes("This window's own processes are not counted.")
  observed.renderer = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8').catch(() => 'null'))
  await shot(app, 'resources-measured', { keepFocus: true })

  // Closing the popover stops sampling: reopening starts a new watch whose first sample has no CPU.
  // Its trigger toggles it closed (WebDriver's click outside reaches no Radix outside-press).
  await resources(app).click()
  await browser.$('[data-slot="popover-content"][data-state="open"]').waitForDisplayed({ reverse: true })
  await browser.execute(() => document.activeElement?.blur?.())
  // A tooltip that shows the readout also watches it (the spec); record whether one is open.
  observed.tooltipAfterClose = await browser.$('[data-slot="tooltip-content"]').isExisting()
  await new Promise((resolve) => setTimeout(resolve, 6000))
  const beforeReopen = (await recorded(app)).texts.length
  await openResources(app)
  await until(async () => !(await popoverText(app)).includes(firstSample), 'CPU after reopening', 20000)
  const reopened = (await recorded(app)).texts.slice(beforeReopen)
  observed.reopened = reopened.map(({ text }) => text.includes(firstSample))
  observed.samplingStoppedOnClose = reopened.some(({ text }) => text.includes(firstSample))

  // Hiding the window: does WKWebView report it hidden, and does sampling stop meanwhile?
  const hidden = await hostWindow(app.control, 'hide')
  observed.hideRequested = hidden.requested
  await until(
    async () => (await pageWindow(app.browser)).visibility === 'hidden',
    'the hidden window reports hidden',
    10000
  ).catch(() => {})
  observed.pageWhileHidden = await pageWindow(app.browser)
  await new Promise((resolve) => setTimeout(resolve, 6000))
  const beforeShow = (await recorded(app)).texts.length
  observed.popoverOpenWhileHidden = (await popoverText(app)) !== null
  await hostWindow(app.control, 'restore')
  await until(async () => (await pageWindow(app.browser)).visibility === 'visible', 'the window shows again', 10000)
  if ((await popoverText(app)) === null) {
    observed.popoverClosedByHide = true
    await openResources(app)
  }
  await until(async () => !(await popoverText(app)).includes(firstSample), 'CPU after showing again', 20000)
  const shown = (await recorded(app)).texts.slice(beforeShow)
  observed.visibilityEvents = (await recorded(app)).visibility
  observed.samplingStoppedWhileHidden = shown.some(({ text }) => text.includes(firstSample))

  // Choosing the row opens its Session and closes the popover.
  await app.newSession()
  await openResources(app)
  await row().waitForDisplayed()
  await row().click()
  await until(
    async () =>
      (await browser
        .$('[data-session-id]')
        .getAttribute('data-session-id')
        .catch(() => null)) === id,
    'the row opened its Session'
  )
  assert.equal(await popoverText(app), null, 'the popover closed')
  observed.rowOpened = id
  await app.choose('Allow once')
  await until(async () => (await app.state()) === 'completed', 'the Turn settles', 20000)
  app.result.firstSamplePair = firstCaptured
  app.result.windowExcluded = observed.windowNote
}

const approved = ['Design', 'Test app']
/** The first-sample pair joins only when its capture held that state throughout. */
export function statusBarComparison(captures, result) {
  const states = [
    ['keep-awake-active', 'status', 'status-bar/status-bar', 'working'],
    ['keep-awake-menu', 'statusMenu', 'status-bar/status-bar', 'keepAwakeOpen'],
    ...(captures.some((capture) => capture.name === 'resources-measured')
      ? [
          result.windowExcluded
            ? [
                'resources-measured',
                'statusPopover',
                'status-bar/resource-keep-awake-states',
                'resourcesWindowExcludedA'
              ]
            : ['resources-measured', 'statusPopover', 'status-bar/status-bar', 'resourcesOpen'],
          ...(result.firstSamplePair
            ? [
                [
                  'resources-first-sample',
                  'statusPopover',
                  'status-bar/resource-keep-awake-states',
                  'resourcesFirstSampleA'
                ]
              ]
            : [])
        ]
      : [])
  ].filter(([app]) => captures.some((capture) => capture.name === app))
  return {
    fixtures: states.map(([, , file, state]) => [file, state]),
    pairs: states.map(([app, region, file, state]) => ({
      id: `${app}-${state}`,
      design: [shotName(file, state), region],
      app: [app, region],
      labels: approved
    }))
  }
}
