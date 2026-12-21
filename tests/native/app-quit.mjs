import { execFile } from 'node:child_process'
import { readFile, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'

const run = promisify(execFile)
const nativeInput = fileURLToPath(new URL('./macos-quit.swift', import.meta.url))

export const hostPid = async (control) => JSON.parse(await readFile(join(control, 'host.json'), 'utf8')).pid

// Broad cleanup also runs on hidden windows. It tests host shutdown, not either native Quit input.
export const requestTeardown = (browser) => browser.execute(() => window.__TAURI_INTERNALS__.invoke('quit_app'))

/** Command-W as a key press the system delivers, so the page and the window menu both see it. */
export async function pressCloseShortcut(control) {
  await run('/usr/bin/swift', [nativeInput, String(await hostPid(control)), 'close-shortcut'])
}

export async function requestNativeQuit(control, input, until) {
  const pid = await hostPid(control)
  // The terminate input (Dock Quit) reaches the host's AppKit terminate hook, not the menu item.
  const receipt = join(control, input === 'terminate' ? 'terminate-request-pid' : 'quit-menu-pid')
  await rm(receipt, { force: true })
  await run('/usr/bin/swift', [nativeInput, String(pid), input])
  // Observe the actual callback, so a delayed keystroke cannot pass the held-updater case.
  await until(async () => (await readFile(receipt, 'utf8')) === String(pid), `native ${input} reaches the awaited Quit`)
  return pid
}
