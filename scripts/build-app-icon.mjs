import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const icons = fileURLToPath(new URL('../apps/desktop/src-tauri/icons/', import.meta.url))
const draft = fileURLToPath(new URL('../apps/desktop/icon-drafts/', import.meta.url))
const appIcon = join(icons, 'AppIcon.icon')
const output = mkdtempSync(join(tmpdir(), 'bytebite-code-app-icon-'))

try {
  // The centered foreground scale in icon.json is 1024 / 824, so the system
  // shows the same inner 824 units of the drawing as the approved crop.
  for (const layer of ['hammerhead-foreground.svg', 'hammerhead-background.svg']) {
    copyFileSync(join(draft, layer), join(appIcon, 'Assets', layer))
  }
  execFileSync(
    'xcrun',
    [
      'actool',
      '--compile',
      output,
      '--platform',
      'macosx',
      '--target-device',
      'mac',
      '--minimum-deployment-target',
      '10.13',
      '--app-icon',
      'AppIcon',
      '--output-partial-info-plist',
      join(output, 'AppIcon.plist'),
      '--warnings',
      '--errors',
      '--output-format',
      'human-readable-text',
      appIcon
    ],
    { stdio: 'inherit' }
  )

  // Tauri also embeds a PNG for its default window icon.
  execFileSync(
    'sips',
    ['--setProperty', 'format', 'png', join(output, 'AppIcon.icns'), '--out', join(output, 'icon.png')],
    { stdio: 'inherit' }
  )
  for (const file of ['Assets.car', 'AppIcon.icns', 'AppIcon.plist', 'icon.png']) {
    copyFileSync(join(output, file), join(icons, file))
  }
} finally {
  rmSync(output, { recursive: true, force: true })
}
