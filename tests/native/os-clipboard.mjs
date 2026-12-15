/**
 * The operating system's plain-text clipboard, for cases that check what a Copy control really
 * put there and then give the owner's text back. macOS reads and writes through pbpaste and
 * pbcopy with the caller's options, Windows through PowerShell in UTF-8 with the caller's
 * `maxBuffer`.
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
export const readClipboard = (options = {}) =>
  windows ? Buffer.from(powershell(READ, undefined, options), 'utf8') : execFileSync('/usr/bin/pbpaste', options)

/**
 * The clipboard's text. A WebView2 page that copies text stores its line ends as CR LF, the
 * clipboard's convention on Windows; they are read back as the line ends the page wrote.
 */
export const readClipboardText = (options = {}) =>
  windows
    ? powershell(READ, undefined, options).replaceAll('\r\n', '\n')
    : execFileSync('/usr/bin/pbpaste', { ...options, encoding: 'utf8' })

/** Replaces the clipboard's text. */
export const writeClipboard = (input, options = {}) => {
  if (windows) powershell(WRITE, Buffer.isBuffer(input) ? input.toString('utf8') : input, options)
  else execFileSync('/usr/bin/pbcopy', { ...options, input })
}
