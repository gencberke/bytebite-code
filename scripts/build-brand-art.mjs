// Turns raw ByteBite pictures into app assets (GEN-270).
//
// A raw picture is black line and gray fills on white. The asset keeps only how dark each point
// is, as the alpha of a black image, and CSS paints it with the text color (`bytebite-art` in
// main.css). So one file is dark ink in a light theme and light ink in a dark one, and the faint
// texture an image model leaves on the white background is gone.
//
//   node scripts/build-brand-art.mjs [folder with the raw pictures]
//
// The raw pictures are not in Git: by default they are read from the art pack under artifacts/.
// macOS only, like build-app-icon.mjs: `sips` does the resampling.
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { deflateSync } from 'node:zlib'
import { flipBox, readLuminance } from './png-luminance.mjs'

const repo = fileURLToPath(new URL('../', import.meta.url))
const source = process.argv[2] ?? join(repo, 'artifacts/identity/2026-11-25-art-pack/outputs')
const assets = join(repo, 'apps/desktop/src/assets/brand')
const catalog = join(repo, 'apps/desktop/src/components/brand/bytebite-art-catalog.ts')
const previews = join(repo, 'apps/desktop/src/fixtures/assets')

/** `canvas` is the width the whole raw canvas is resampled to, about three times its shown width. */
const drawings = [
  { name: 'hero', file: '030-new-session-hero.png', canvas: 1100 },
  { name: 'noProjects', file: '040-no-projects.png', canvas: 760 }
]

/** Icon candidates keep their own colors: they are shown in a fixture, not painted by a theme. */
const iconPreviews = [
  { file: '100-app-icon-character.png', out: 'app-icon-character.jpg' },
  { file: '090-app-icon-mark.png', out: 'app-icon-mark.jpg' }
]

/**
 * The character icon as a foreground layer, for the fixture that shows it in each macOS icon
 * appearance. The picture is a light shark on a dark tile: the layer keeps how light each point
 * is, so the tile shows through the background, the eyes and the mouth. `smile` is the box of the
 * mouth, in the raw picture's pixels, to turn over.
 */
const iconForeground = {
  file: '100-app-icon-character.png',
  out: 'app-icon-character-foreground.png',
  size: 512,
  smile: { x: 718, y: 458, width: 168, height: 50 }
}
// On the icon the tile is darker than DARK and the shark's white outline lighter than LIGHT.
const DARK = 40
const LIGHT = 245

// Anything lighter than WHITE is background, anything darker than BLACK is full ink.
const WHITE = 238
const BLACK = 26
const MARGIN = 4

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])

function chunk(type, body) {
  const out = Buffer.alloc(12 + body.length)
  out.writeUInt32BE(body.length, 0)
  out.write(type, 4, 'latin1')
  body.copy(out, 8)
  out.writeInt32BE(crc32(out.subarray(4, 8 + body.length)), 8 + body.length)
  return out
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c
})

function crc32(bytes) {
  let c = -1
  for (const byte of bytes) c = crcTable[(c ^ byte) & 255] ^ (c >>> 8)
  return ~c
}

/** Writes a black image whose alpha is `ink`, as an 8-bit gray and alpha PNG. */
function writeInk(path, width, height, ink) {
  const stride = width * 2
  const raw = Buffer.alloc((stride + 1) * height)
  for (let y = 0; y < height; y++) {
    const row = y * (stride + 1)
    // The Up filter: flat areas and vertical edges become runs of zero.
    raw[row] = 2
    for (let x = 0; x < width; x++) {
      const above = y > 0 ? ink[(y - 1) * width + x] : 0
      raw[row + 2 + x * 2] = (ink[y * width + x] - above) & 255
    }
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header[8] = 8
  header[9] = 4
  writeFileSync(
    path,
    Buffer.concat([
      PNG_SIGNATURE,
      chunk('IHDR', header),
      chunk('IDAT', deflateSync(raw, { level: 9 })),
      chunk('IEND', Buffer.alloc(0))
    ])
  )
}

function resample(from, to, width) {
  execFileSync('sips', ['--resampleWidth', String(width), '--setProperty', 'format', 'png', from, '--out', to], {
    stdio: 'ignore'
  })
}

const work = mkdtempSync(join(tmpdir(), 'bytebite-art-'))
try {
  mkdirSync(assets, { recursive: true })
  const entries = []
  for (const drawing of drawings) {
    const resized = join(work, `${drawing.name}.png`)
    resample(join(source, drawing.file), resized, drawing.canvas)
    const { width, height, luminance } = readLuminance(resized)

    const ink = Buffer.alloc(width * height)
    let left = width
    let top = height
    let right = -1
    let bottom = -1
    for (let i = 0; i < ink.length; i++) {
      const value = Math.round((255 * Math.min(Math.max(WHITE - luminance[i], 0), WHITE - BLACK)) / (WHITE - BLACK))
      ink[i] = value
      if (value < 16) continue
      const x = i % width
      const y = (i - x) / width
      if (x < left) left = x
      if (x > right) right = x
      if (y < top) top = y
      if (y > bottom) bottom = y
    }
    if (right < 0) throw new Error(`${drawing.file} has no ink`)

    // Trim to the drawing, so the asset's own size is the drawing's size.
    left = Math.max(left - MARGIN, 0)
    top = Math.max(top - MARGIN, 0)
    right = Math.min(right + MARGIN, width - 1)
    bottom = Math.min(bottom + MARGIN, height - 1)
    const trimmedWidth = right - left + 1
    const trimmedHeight = bottom - top + 1
    const trimmed = Buffer.alloc(trimmedWidth * trimmedHeight)
    for (let y = 0; y < trimmedHeight; y++)
      ink.copy(trimmed, y * trimmedWidth, (top + y) * width + left, (top + y) * width + right + 1)

    const out = `${drawing.name.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`)}.png`
    writeInk(join(assets, out), trimmedWidth, trimmedHeight, trimmed)
    entries.push({ ...drawing, out, width: trimmedWidth, height: trimmedHeight })
    console.log(`${out}  ${trimmedWidth}×${trimmedHeight}`)
  }

  writeFileSync(
    catalog,
    [
      '// Generated by scripts/build-brand-art.mjs from the raw pictures. Do not edit.',
      ...entries.map((entry) => `import ${entry.name} from '@/assets/brand/${entry.out}'`),
      '',
      '/** Each ByteBite drawing with its pixel size, so it holds its place before the file loads. */',
      'export const bytebiteArt = {',
      entries
        .map((entry) => `  ${entry.name}: { src: ${entry.name}, width: ${entry.width}, height: ${entry.height} }`)
        .join(',\n'),
      '} as const',
      ''
    ].join('\n')
  )

  for (const preview of iconPreviews) {
    execFileSync(
      'sips',
      [
        '--resampleWidth',
        '512',
        '--setProperty',
        'format',
        'jpeg',
        '--setProperty',
        'formatOptions',
        '85',
        join(source, preview.file),
        '--out',
        join(previews, preview.out)
      ],
      { stdio: 'ignore' }
    )
    console.log(`${preview.out}  512×512 (fixture only)`)
  }

  const raw = readLuminance(join(source, iconForeground.file))
  const scale = iconForeground.size / raw.width
  const resized = join(work, iconForeground.out)
  resample(join(source, iconForeground.file), resized, iconForeground.size)
  const icon = readLuminance(resized)
  const { x, y, width, height } = iconForeground.smile
  flipBox(icon, {
    x: Math.round(x * scale),
    y: Math.round(y * scale),
    width: Math.round(width * scale),
    height: Math.round(height * scale)
  })
  const light = Buffer.alloc(icon.width * icon.height)
  for (let i = 0; i < light.length; i++)
    light[i] = Math.round((255 * Math.min(Math.max(icon.luminance[i] - DARK, 0), LIGHT - DARK)) / (LIGHT - DARK))
  writeInk(join(previews, iconForeground.out), icon.width, icon.height, light)
  console.log(`${iconForeground.out}  ${icon.width}×${icon.height} (fixture only)`)
} finally {
  rmSync(work, { recursive: true, force: true })
}
