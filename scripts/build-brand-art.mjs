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
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { deflateSync, inflateSync } from 'node:zlib'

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

// Anything lighter than WHITE is background, anything darker than BLACK is full ink.
const WHITE = 238
const BLACK = 26
const MARGIN = 4

const PNG_SIGNATURE = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])
const CHANNELS = { 0: 1, 2: 3, 4: 2, 6: 4 }

/** Reads an 8-bit, non-interlaced PNG into one luminance byte per pixel. */
function readLuminance(path) {
  const file = readFileSync(path)
  if (!file.subarray(0, 8).equals(PNG_SIGNATURE)) throw new Error(`${path} is not a PNG`)
  let header
  const data = []
  for (let at = 8; at < file.length;) {
    const length = file.readUInt32BE(at)
    const type = file.toString('latin1', at + 4, at + 8)
    const body = file.subarray(at + 8, at + 8 + length)
    if (type === 'IHDR') header = body
    if (type === 'IDAT') data.push(body)
    at += 12 + length
  }
  const width = header.readUInt32BE(0)
  const height = header.readUInt32BE(4)
  const channels = CHANNELS[header[9]]
  if (header[8] !== 8 || !channels || header[12] !== 0)
    throw new Error(`${path}: only 8-bit, non-interlaced PNGs are read`)

  const raw = inflateSync(Buffer.concat(data))
  const stride = width * channels
  const pixels = Buffer.alloc(stride * height)
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)]
    const row = y * (stride + 1) + 1
    for (let x = 0; x < stride; x++) {
      const left = x >= channels ? pixels[y * stride + x - channels] : 0
      const up = y > 0 ? pixels[(y - 1) * stride + x] : 0
      const upLeft = y > 0 && x >= channels ? pixels[(y - 1) * stride + x - channels] : 0
      let predicted = 0
      if (filter === 1) predicted = left
      else if (filter === 2) predicted = up
      else if (filter === 3) predicted = (left + up) >> 1
      else if (filter === 4) {
        const estimate = left + up - upLeft
        const toLeft = Math.abs(estimate - left)
        const toUp = Math.abs(estimate - up)
        const toUpLeft = Math.abs(estimate - upLeft)
        predicted = toLeft <= toUp && toLeft <= toUpLeft ? left : toUp <= toUpLeft ? up : upLeft
      }
      pixels[y * stride + x] = (raw[row + x] + predicted) & 255
    }
  }

  const luminance = Buffer.alloc(width * height)
  for (let i = 0; i < width * height; i++) {
    const at = i * channels
    luminance[i] =
      channels < 3 ? pixels[at] : Math.round(0.2126 * pixels[at] + 0.7152 * pixels[at + 1] + 0.0722 * pixels[at + 2])
  }
  return { width, height, luminance }
}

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
} finally {
  rmSync(work, { recursive: true, force: true })
}
