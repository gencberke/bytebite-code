/**
 * The operating system's plain-text clipboard, for cases that check what a Copy control really
 * put there and then give the owner's text back. macOS reads and writes through pbpaste and
 * pbcopy with the caller's options, Windows through PowerShell in UTF-8 with the caller's
 * `maxBuffer`. On Linux use the X11 clipboard's UTF8_STRING target on an isolated display.
 */
import { execFileSync } from 'node:child_process'

const windows = process.platform === 'win32'
const powershell = (script, input, { maxBuffer } = {}) =>
  execFileSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {
    encoding: 'utf8',
    input,
    ...(maxBuffer && { maxBuffer }),
    windowsHide: true
  })
const READ = '[Console]::OutputEncoding = [Text.Encoding]::UTF8; [Console]::Out.Write((Get-Clipboard -Raw))'
const WRITE =
  '[Console]::InputEncoding = [Text.Encoding]::UTF8; $text = [Console]::In.ReadToEnd(); ' +
  'if ($text.Length) { Set-Clipboard -Value $text } else { Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::Clear() }'

/** The clipboard's text as bytes, to put back unchanged later. */
export function readClipboard(options = {}) {
  if (windows) return Buffer.from(powershell(READ, undefined, options), 'utf8')
  if (process.platform !== 'linux') return execFileSync('/usr/bin/pbpaste', options)
  try {
    return execFileSync('xclip', ['-selection', 'clipboard', '-out', '-target', 'UTF8_STRING'], {
      timeout: 10000,
      stdio: 'pipe',
      ...options
    })
  } catch (error) {
    // A fresh Xvfb display has no clipboard owner. Other failures (including
    // a missing display or an oversized transfer) must fail the check.
    if (error.status === 1 && /^Error: target (?:STRING|UTF8_STRING) not available\s*$/.test(String(error.stderr)))
      return Buffer.alloc(0)
    throw error
  }
}

/** Compare the exact text, including mixed line endings. */
export const readClipboardText = (options = {}) => readClipboard(options).toString('utf8')

/** Replaces the clipboard's text. */
export const writeClipboard = (input, options = {}) => {
  if (windows) powershell(WRITE, Buffer.isBuffer(input) ? input.toString('utf8') : input, options)
  else if (process.platform === 'linux') {
    // xclip forks to serve the selection until the next copy. Do not let
    // that child hold open the pipes execFileSync waits for.
    execFileSync('xclip', ['-selection', 'clipboard', '-in', '-target', 'UTF8_STRING'], {
      ...options,
      input,
      timeout: 10000,
      stdio: ['pipe', 'ignore', 'ignore']
    })
  } else execFileSync('/usr/bin/pbcopy', { ...options, input })
}
