/**
 * Visibility of an acceptance host's own window. macOS may relaunch the fixture host hidden;
 * WebKit then reports `document.visibilityState === 'hidden'` and delivers no animation
 * frames, so a frame wait would hang until the WebDriver script timeout. The shared open
 * path restores the window by the host PID from this launch's control directory, never by
 * application name, and fails fast with the page and macOS state when it cannot. Windows reports
 * the state of the host's own top-level windows through user32 and uses minimization for hide.
 */
import { execFile } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { setTimeout } from 'node:timers/promises'
import { hostPid } from './app-quit.mjs'
import { linuxWindow } from './linux-window.mjs'

const run = promisify(execFile)
const nativeWindow = fileURLToPath(new URL('./macos-window-visibility.swift', import.meta.url))
const windowsWindow = fileURLToPath(new URL('./windows-window-visibility.ps1', import.meta.url))

/** Longest wait for the page to report visible after the host is unhidden and activated. */
export const VISIBLE_WITHIN_MS = 10000

/** What the page itself reports: the signal frame-dependent reads depend on. */
export const pageWindow = (browser) =>
  browser.execute(() => ({ visibility: document.visibilityState, focused: document.hasFocus() }))

/**
 * Queries or controls the owned host. Windows uses minimization for hide: `state`, `hide` or `restore`. The result
 * holds `screenLocked`, `running`, `hidden`, `active` (read before acting) and `requested`.
 * The first call compiles the Swift helper; later calls reuse the toolchain's cache.
 */
export async function hostWindow(control, mode = 'state') {
  const pid = await hostPid(control)
  if (process.platform === 'linux') return linuxWindow(pid, mode)
  if (process.platform === 'win32') {
    // A hidden HWND may keep drawing. Minimize the owned window and
    // let the caller verify WebView2 visibility independently.
    if (!['state', 'close', 'hide', 'restore', 'maximize'].includes(mode))
      throw new Error(`No Windows window helper for ${mode}`)
    const { stdout } = await run(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', windowsWindow, String(pid), mode],
      { timeout: 60000, windowsHide: true }
    )
    return JSON.parse(stdout)
  }
  const { stdout } = await run('/usr/bin/swift', [nativeWindow, String(pid), mode], { timeout: 60000 })
  return JSON.parse(stdout)
}

/** For a step that needs the window in front: another app may have taken it since launch. */
export async function bringToFront(app) {
  await hostWindow(app.control, 'restore')
  const end = Date.now() + 5000
  while (!(await pageWindow(app.browser)).focused) {
    if (Date.now() > end) throw new Error('The acceptance window could not come to the front')
    await setTimeout(30)
  }
}

async function pageUntil(browser, wanted, timeout) {
  const end = Date.now() + timeout
  let page = await pageWindow(browser)
  while (page.visibility !== wanted && Date.now() < end) {
    await setTimeout(30)
    page = await pageWindow(browser)
  }
  return page
}

/**
 * Makes the owned host's window visible before frame-dependent reads and captures. Resolves
 * with what was observed; rejects at once on a missing host, otherwise after `timeout` ms with
 * the page and host state. A locked screen draws no window at all, so nothing can be restored:
 * the result says so and the case goes on, because checks that read the DOM, the store or the
 * provider journal still observe real behavior. A frame-dependent wait then times out, and the
 * failure's `windowAtFailure.host.screenLocked` names the cause.
 */
export async function restoreVisibility(browser, control, { timeout = VISIBLE_WITHIN_MS } = {}) {
  const before = await pageWindow(browser)
  if (before.visibility === 'visible') return { restored: false, page: before }
  const host = await hostWindow(control, 'restore')
  const facts = () => `page ${JSON.stringify(before)}, host before restore ${JSON.stringify(host)}`
  if (host.screenLocked) return { restored: false, screenLocked: true, page: before, host }
  if (!host.running) throw new Error(`The acceptance host ${host.pid} is not a running application (${facts()})`)
  const page = await pageUntil(browser, 'visible', timeout)
  if (page.visibility === 'visible') return { restored: true, page, host }
  const now = await hostWindow(control).catch((error) => String(error))
  throw new Error(
    `The fixture window stayed ${page.visibility} for ${timeout} ms after unhiding and activating host ` +
      `${host.pid} (${facts()}, page now ${JSON.stringify(page)}, host now ${JSON.stringify(now)})`
  )
}

/** Hides the owned host and waits, at most `timeout` ms, for the page to report hidden. */
export async function hideHost(browser, control, timeout = VISIBLE_WITHIN_MS) {
  const host = await hostWindow(control, 'hide')
  const page = await pageUntil(browser, 'hidden', timeout)
  if (page.visibility !== 'hidden')
    throw new Error(`Hiding host ${host.pid} left the page ${JSON.stringify(page)} after ${timeout} ms`)
  return { page, host }
}

/**
 * Whether two animation frames arrive within `bound` ms, measured by the page. A page timer
 * ends the wait, so a hidden window answers false instead of hanging the WebDriver session.
 */
export const framesWithin = (browser, bound) =>
  browser.executeAsync((bound, done) => {
    const timer = window.setTimeout(() => done(false), bound)
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        window.clearTimeout(timer)
        done(true)
      })
    )
  }, bound)
