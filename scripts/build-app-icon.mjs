import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const icons = fileURLToPath(new URL('../apps/desktop/src-tauri/icons/', import.meta.url))
const previews = fileURLToPath(new URL('../apps/desktop/src/fixtures/assets/', import.meta.url))
const appIcon = join(icons, 'AppIcon.icon')
// Icon Composer's renderer is distinct from the asset compiler named ictool on PATH.
const developer = execFileSync('xcode-select', ['--print-path'], { encoding: 'utf8' }).trim()
const renderer = join(developer, '../Applications/Icon Composer.app/Contents/Executables/ictool')
const appearances = ['ClearDark', 'ClearLight', 'TintedDark']
const output = mkdtempSync(join(tmpdir(), 'bytebite-code-app-icon-'))

try {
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
  // The gallery uses the window PNG for Default and Dark, which share this artwork.
  // Export the system treatments so a browser doesn't have to imitate them.
  for (const appearance of appearances) {
    execFileSync(renderer, [
      appIcon,
      '--export-image',
      '--output-file',
      join(output, `akinti-${appearance}.png`),
      '--platform',
      'macOS',
      '--rendition',
      appearance,
      '--width',
      '256',
      '--height',
      '256',
      '--scale',
      '1',
      ...(appearance === 'TintedDark' ? ['--tint-color', '0.6', '--tint-strength', '0.74'] : [])
    ])
  }
  for (const file of ['Assets.car', 'AppIcon.icns', 'AppIcon.plist', 'icon.png']) {
    copyFileSync(join(output, file), join(icons, file))
  }
  for (const appearance of appearances) {
    const file = `akinti-${appearance}.png`
    copyFileSync(join(output, file), join(previews, file))
  }
} finally {
  rmSync(output, { recursive: true, force: true })
}
