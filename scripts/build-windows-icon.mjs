import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// The Windows executable and window icon. tauri-build embeds icons/icon.ico
// as the executable's resource and fails without it. It is derived from the
// tracked icon.png, which scripts/build-app-icon.mjs regenerates on macOS from
// the approved layers, so this runs on any platform after that one.
const desktop = fileURLToPath(new URL('../apps/desktop/', import.meta.url))
const icons = join(desktop, 'src-tauri', 'icons')
const tauri = createRequire(join(desktop, 'package.json')).resolve('@tauri-apps/cli/tauri.js')
const output = mkdtempSync(join(tmpdir(), 'bytebite-code-windows-icon-'))

try {
  execFileSync(process.execPath, [tauri, 'icon', join(icons, 'icon.png'), '--output', output], { stdio: 'inherit' })
  copyFileSync(join(output, 'icon.ico'), join(icons, 'icon.ico'))
} finally {
  rmSync(output, { recursive: true, force: true })
}
