// Turns the raw ByteBite pictures into drawings made of characters (GEN-270): ByteBite swimming
// and the crew. ByteBite's faces are not converted; they are composed by hand in bytebite-faces.ts.
//
// A raw picture is black line and gray fills on white. Each character cell is read three ways:
// a cell the black line passes through takes the stroke that runs the line's way (- _ | / \),
// a cell filled with gray takes a tone character, and a solid black cell (an eye) takes `@`.
// So the outline stays a line and the fills stay tone, as in the drawing.
//
//   node scripts/bytebite-ascii.mjs [folder with the raw pictures] [--print name|all]
//
// The raw pictures are not in Git: by default they are read from the art pack under artifacts/.
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { flipBox, readLuminance } from './png-luminance.mjs'

const repo = fileURLToPath(new URL('../', import.meta.url))
const args = process.argv.slice(2)
const print = args.includes('--print') ? args[args.indexOf('--print') + 1] : undefined
const source =
  args.find((arg, i) => !arg.startsWith('--') && args[i - 1] !== '--print') ??
  join(repo, 'artifacts/identity/2026-11-25-art-pack/outputs')
const output = join(repo, 'apps/desktop/src/components/brand/bytebite-ascii.ts')

const crew = ['bala', 'thres', 'reef', 'puff', 'manta', 'lumo', 'kali', 'tide', 'nori']

/** `cols` is the drawing's width in characters; `smile` is the box of a mouth to turn over. */
const drawings = [
  {
    group: 'swimming',
    name: 'swimming',
    file: '030-new-session-hero.png',
    cols: 96,
    smile: { x: 1030, y: 398, width: 110, height: 38 }
  },
  ...crew.map((name, i) => ({ group: 'crew', name, file: `${330 + i * 10}-crew-${name}.png`, cols: 52 }))
]

// A character cell is about twice as tall as it is wide.
const CELL_ASPECT = 0.5
// Ink is how dark a pixel is, from 0 (white) to 1 (black). The line is black; fills are gray.
const WHITE = 238
const BLACK = 26
const LINE = 0.88
const FILL = 0.22

function inkOf(picture, region) {
  const { x, y, width, height } = region
  const ink = new Float32Array(width * height)
  for (let row = 0; row < height; row++) {
    for (let col = 0; col < width; col++) {
      const value = picture.luminance[(y + row) * picture.width + x + col]
      ink[row * width + col] = Math.min(Math.max(WHITE - value, 0), WHITE - BLACK) / (WHITE - BLACK)
    }
  }
  return { ink, width, height }
}

/** The box around everything drawn, so the characters start at the drawing and not at the canvas. */
function trim({ ink, width, height }) {
  let left = width
  let top = height
  let right = -1
  let bottom = -1
  for (let i = 0; i < ink.length; i++) {
    if (ink[i] < FILL) continue
    const x = i % width
    const y = (i - x) / width
    if (x < left) left = x
    if (x > right) right = x
    if (y < top) top = y
    if (y > bottom) bottom = y
  }
  if (right < 0) throw new Error('nothing is drawn in this region')
  return { left, top, right, bottom }
}

/**
 * Thins the black line to one pixel (Zhang and Suen's thinning), so a stroke lands in one row of
 * cells however thick it was drawn. Returns 1 where the thinned line runs.
 */
function thin({ ink, width, height }) {
  const on = new Uint8Array(width * height)
  for (let i = 0; i < ink.length; i++) on[i] = ink[i] >= LINE ? 1 : 0
  const clear = []
  for (let changed = true; changed;) {
    changed = false
    for (const first of [true, false]) {
      clear.length = 0
      for (let y = 1; y < height - 1; y++) {
        for (let x = 1; x < width - 1; x++) {
          const i = y * width + x
          if (!on[i]) continue
          const n = on[i - width]
          const ne = on[i - width + 1]
          const e = on[i + 1]
          const se = on[i + width + 1]
          const s = on[i + width]
          const sw = on[i + width - 1]
          const w = on[i - 1]
          const nw = on[i - width - 1]
          const neighbours = n + ne + e + se + s + sw + w + nw
          if (neighbours < 2 || neighbours > 6) continue
          const ring = [n, ne, e, se, s, sw, w, nw, n]
          let steps = 0
          for (let k = 0; k < 8; k++) if (!ring[k] && ring[k + 1]) steps++
          if (steps !== 1) continue
          if (first ? n * e * s || e * s * w : n * e * w || n * s * w) continue
          clear.push(i)
        }
      }
      for (const i of clear) on[i] = 0
      if (clear.length) changed = true
    }
  }
  return on
}

/**
 * Finds what is drawn solid black instead of as a line: an eye, a dark cap. A pixel is solid when
 * black reaches further around it than a line is thick. Returns 1 for those pixels.
 */
function solids({ ink, width, height }, thinned) {
  let black = 0
  let length = 0
  for (let i = 0; i < ink.length; i++) {
    if (ink[i] >= LINE) black++
    if (thinned[i]) length++
  }
  // Black area over the thinned line's length is about the thickness of the line.
  const reach = Math.max(2, Math.round((0.8 * black) / Math.max(length, 1)))
  const rows = new Uint8Array(width * height)
  for (let y = 0; y < height; y++) {
    let run = 0
    for (let x = 0; x < width; x++) {
      run = ink[y * width + x] >= LINE ? run + 1 : 0
      // A run of 2 * reach + 1 black pixels ending here is centered `reach` pixels back.
      if (run > 2 * reach) rows[y * width + x - reach] = 1
    }
  }
  const solid = new Uint8Array(width * height)
  for (let x = 0; x < width; x++) {
    let run = 0
    for (let y = 0; y < height; y++) {
      run = rows[y * width + x] ? run + 1 : 0
      if (run > 2 * reach) solid[(y - reach) * width + x] = 1
    }
  }
  return solid
}

function toCharacters(image, cols) {
  const { ink, width } = image
  const box = trim(image)
  const thinned = thin(image)
  const solid = solids(image, thinned)
  const cellWidth = (box.right - box.left + 1) / cols
  const cellHeight = cellWidth / CELL_ASPECT
  const rows = Math.ceil((box.bottom - box.top + 1) / cellHeight)
  // A stroke counts in a cell when the thinned line runs through a good part of it.
  const enough = cellWidth * 0.45

  const lines = []
  for (let row = 0; row < rows; row++) {
    let text = ''
    for (let col = 0; col < cols; col++) {
      const x0 = Math.round(box.left + col * cellWidth)
      const x1 = Math.round(box.left + (col + 1) * cellWidth)
      const y0 = Math.round(box.top + row * cellHeight)
      const y1 = Math.min(Math.round(box.top + (row + 1) * cellHeight), image.height)
      let count = 0
      let core = 0
      let tone = 0
      let gray = 0
      const run = []
      for (let y = y0; y < y1; y++) {
        for (let x = x0; x < x1; x++) {
          count++
          const value = ink[y * width + x]
          if (value < LINE) {
            tone += value
            gray++
          }
          if (solid[y * width + x]) core++
          if (thinned[y * width + x]) run.push([x - x0, y - y0])
        }
      }
      const fill = gray ? tone / gray : 0
      if (core / count >= 0.1) text += '@'
      else if (run.length >= enough) text += stroke(run, y1 - y0)
      else if (fill < 0.1) text += ' '
      else if (fill < 0.26) text += '.'
      else if (fill < 0.5) text += ':'
      else if (fill < 0.66) text += '+'
      else text += '#'
    }
    lines.push(single(text).replace(/\s+$/, ''))
  }
  while (lines.length && !lines[0]) lines.shift()
  while (lines.length && !lines.at(-1)) lines.pop()
  return lines.join('\n')
}

/**
 * A slanted or upright line often crosses two or three cells of a row, which draws it double.
 * Keeps the middle stroke of each such run, so the line is one character wide.
 */
function single(text) {
  return text.replace(/\/{2,}|\\{2,}|\|{2,}/g, (run) => {
    const keep = (run.length - 1) >> 1
    return ' '.repeat(keep) + run[0] + ' '.repeat(run.length - 1 - keep)
  })
}

/** The character for a cell the line passes through: the stroke that runs the line's way. */
function stroke(run, cellHeight) {
  let meanX = 0
  let meanY = 0
  for (const [x, y] of run) {
    meanX += x
    meanY += y
  }
  meanX /= run.length
  meanY /= run.length
  let xx = 0
  let yy = 0
  let xy = 0
  for (const [x, y] of run) {
    xx += (x - meanX) ** 2
    yy += (y - meanY) ** 2
    xy += (x - meanX) * (y - meanY)
  }
  const angle = ((0.5 * Math.atan2(2 * xy, xx - yy) * 180) / Math.PI + 180) % 180
  const height = meanY / cellHeight
  if (angle < 24 || angle > 156) return height > 0.62 ? '_' : height < 0.3 ? '"' : '-'
  if (angle > 66 && angle < 114) return '|'
  // Image y grows downward: an angle below 90 runs down to the right.
  return angle < 90 ? '\\' : '/'
}

const result = {}
for (const drawing of drawings) {
  const picture = readLuminance(join(source, drawing.file))
  if (drawing.smile) flipBox(picture, drawing.smile)
  const region = { x: 0, y: 0, width: picture.width, height: picture.height }
  const text = toCharacters(inkOf(picture, region), drawing.cols)
  if (drawing.group === drawing.name) result[drawing.name] = text
  else (result[drawing.group] ??= {})[drawing.name] = text
  if (print === drawing.name || print === 'all') console.log(`\n--- ${drawing.name}\n${text}`)
}

if (!print) {
  writeFileSync(
    output,
    `// Generated by scripts/bytebite-ascii.mjs from the raw pictures. Do not edit.\n\n/** Drawings in characters: ByteBite swimming, and each member of the crew. */\nexport const bytebiteAscii = ${JSON.stringify(result, null, 2)} as const\n`
  )
  console.log(`${drawings.length} drawings written`)
}
