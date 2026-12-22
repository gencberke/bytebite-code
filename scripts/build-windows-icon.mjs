import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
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
  // The macOS tile occupies the middle 206px of the 256px canvas. Use the
  // tile as the Windows viewport so every ICO size fills its square.
  const source = join(output, 'windows.svg')
  const png = readFileSync(join(icons, 'icon.png')).toString('base64')
  writeFileSync(
    source,
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="25 25 206 206">
      <image width="256" height="256" href="data:image/png;base64,${png}"/>
    </svg>`
  )
  // Rasterize once at full size. Direct SVG rendering at 16/24px aliases
  // the fine highlights, while the PNG path filters them when downscaling.
  execFileSync(process.execPath, [tauri, 'icon', source, '--png', '256', '--output', output])
  execFileSync(process.execPath, [tauri, 'icon', join(output, '256x256.png'), '--output', output], {
    stdio: 'inherit'
  })
  copyFileSync(join(output, 'icon.ico'), join(icons, 'icon.ico'))
} finally {
  rmSync(output, { recursive: true, force: true })
}
