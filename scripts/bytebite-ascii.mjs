// Turns the raw ByteBite pictures into drawings made of characters (GEN-270), in the manner of the
// ASCII hammerhead (hammerhead-sketches.mjs): a filled shape whose characters grow denser toward
// its middle, so thick parts read as volume.
//
// A raw picture is black line and gray fills on white. The figure is everything the white around
// the drawing cannot reach, where that white does not pass through a narrow opening: a drawing's
// lines do not always close. A cell's character comes from how deep in the figure it lies and how
// dark the picture's fill is there; a line drawn inside the figure (an eye, a mouth, a gill) takes
// the densest characters, so it reads on the fill.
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

const faces = ['neutral', 'happy', 'focused', 'thinking', 'needsYou', 'surprised', 'oops', 'tired', 'asleep']
const crew = ['bala', 'thres', 'reef', 'puff', 'manta', 'lumo', 'kali', 'tide', 'nori']

/** The mouths the pictures draw as an arc that curves down, as boxes in the picture's pixels. */
const frowns = {
  '030-new-session-hero.png': [{ x: 1030, y: 398, width: 110, height: 38 }],
  '020-expressions.png': [
    { x: 262, y: 182, width: 76, height: 26 },
    { x: 731, y: 515, width: 76, height: 26 }
  ]
}

/** The face sheet is a grid of three columns; its rows start at these pixels. */
const FACE_ROWS = [0, 335, 655, 1024]

/**
 * `cols` is the drawing's width in characters, fewer when it would be taller than `rows`. `cell`
 * picks one face of the sheet. `opening` is the widest gap in a drawing's outline that still
 * closes the figure, in line thicknesses: wide for the crew, whose lines are loose; narrow for a
 * face, whose mark above the head must stay apart from it. A face's open neck is closed instead.
 */
const drawings = [
  { group: 'swimming', name: 'swimming', file: '030-new-session-hero.png', cols: 96, opening: 3.5 },
  ...faces.map((name, i) => ({
    group: 'faces',
    name,
    file: '020-expressions.png',
    cell: i,
    cols: 64,
    opening: 0.5,
    closeNeck: true
  })),
  ...crew.map((name, i) => ({
    group: 'crew',
    name,
    file: `${330 + i * 10}-crew-${name}.png`,
    cols: 56,
    rows: 26,
    opening: 3.5
  }))
]

// Ink from faint to dense, as in the hammerhead. A character cell is about twice as tall as wide.
const ramp = ' .,:-=+*#%@'
const CELL_ASPECT = 0.5
// Ink is how dark a pixel is, from 0 (white) to 1 (black). The line is black; fills are gray.
const WHITE = 238
const BLACK = 26
const LINE = 0.8
// The white around the drawing is lighter than this; a fill or the edge of a line is not.
const PAPER = 0.15
// The darkest fill the pictures use.
const DARKEST_FILL = 0.7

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

/** Joins the two ends of the lowest lines with a stroke, so a face's open neck encloses the head. */
function closeNeck({ ink, width }, thickness) {
  let bottom = -1
  for (let i = ink.length - 1; i >= 0 && bottom < 0; i--) if (ink[i] >= LINE) bottom = Math.floor(i / width)
  if (bottom < 0) return
  let left = width
  let right = -1
  const top = Math.max(bottom - thickness, 0)
  for (let y = top; y <= bottom; y++) {
    for (let x = 0; x < width; x++) {
      if (ink[y * width + x] < LINE) continue
      if (x < left) left = x
      if (x > right) right = x
    }
  }
  for (let y = top; y <= bottom; y++) for (let x = left; x <= right; x++) ink[y * width + x] = 1
}

/**
 * For each pixel, the distance in pixels to the nearest pixel where `from` holds: two sweeps,
 * down and right, then up and left.
 */
function distanceFrom(from, width, height) {
  const distance = new Float32Array(width * height)
  for (let i = 0; i < distance.length; i++) distance[i] = from(i) ? 0 : 1e9
  const DIAGONAL = Math.SQRT2
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x
      let best = distance[i]
      if (x > 0) best = Math.min(best, distance[i - 1] + 1)
      if (y > 0) {
        best = Math.min(best, distance[i - width] + 1)
        if (x > 0) best = Math.min(best, distance[i - width - 1] + DIAGONAL)
        if (x < width - 1) best = Math.min(best, distance[i - width + 1] + DIAGONAL)
      }
      distance[i] = best
    }
  }
  for (let y = height - 1; y >= 0; y--) {
    for (let x = width - 1; x >= 0; x--) {
      const i = y * width + x
      let best = distance[i]
      if (x < width - 1) best = Math.min(best, distance[i + 1] + 1)
      if (y < height - 1) {
        best = Math.min(best, distance[i + width] + 1)
        if (x < width - 1) best = Math.min(best, distance[i + width + 1] + DIAGONAL)
        if (x > 0) best = Math.min(best, distance[i + width - 1] + DIAGONAL)
      }
      distance[i] = best
    }
  }
  return distance
}

/**
 * How far each pixel of the figure lies from the white around the drawing, in pixels; 0 for that
 * white itself. The white around the drawing is what a disc of radius `opening` can sweep when it
 * starts at the picture's edges and stays on pale pixels: it does not enter the figure through a
 * gap in the outline, an open neck or the space between two tentacles.
 */
function depthOf({ ink, width, height }, opening) {
  const clearance = distanceFrom((i) => ink[i] >= PAPER, width, height)
  const swept = new Uint8Array(width * height)
  const queue = []
  const reach = (i) => {
    if (swept[i] || clearance[i] <= opening) return
    swept[i] = 1
    queue.push(i)
  }
  for (let x = 0; x < width; x++) {
    reach(x)
    reach((height - 1) * width + x)
  }
  for (let y = 0; y < height; y++) {
    reach(y * width)
    reach(y * width + width - 1)
  }
  while (queue.length) {
    const i = queue.pop()
    const x = i % width
    if (x > 0) reach(i - 1)
    if (x < width - 1) reach(i + 1)
    if (i >= width) reach(i - width)
    if (i < width * (height - 1)) reach(i + width)
  }
  // The disc's center stayed `opening` away from the drawing; the disc itself reached this far.
  const fromSwept = distanceFrom((i) => swept[i] === 1, width, height)
  return distanceFrom((i) => ink[i] < PAPER && fromSwept[i] <= opening, width, height)
}

function toCharacters(image, { cols, rows: mostRows, opening }, thickness) {
  const { ink, width, height } = image
  const depth = depthOf(image, thickness * opening)
  let left = width
  let top = height
  let right = -1
  let bottom = -1
  for (let i = 0; i < depth.length; i++) {
    if (!depth[i]) continue
    const x = i % width
    const y = (i - x) / width
    if (x < left) left = x
    if (x > right) right = x
    if (y < top) top = y
    if (y > bottom) bottom = y
  }
  if (right < 0) throw new Error('nothing is drawn in this region')

  // A tall drawing takes fewer columns, so every drawing of a group fits the same height.
  const tallest = mostRows ? Math.floor((mostRows * (right - left + 1)) / (CELL_ASPECT * (bottom - top + 1))) : cols
  cols = Math.min(cols, tallest)
  const cellWidth = (right - left + 1) / cols
  const cellHeight = cellWidth / CELL_ASPECT
  const rows = Math.ceil((bottom - top + 1) / cellHeight)
  // A line this deep in the figure is not its outline: it is drawn inside the figure.
  const inside = thickness * 1.5

  const cells = []
  let deepest = 0
  for (let row = 0; row < rows; row++) {
    for (let col = 0; col < cols; col++) {
      const x0 = Math.round(left + col * cellWidth)
      const x1 = Math.min(Math.round(left + (col + 1) * cellWidth), width)
      const y0 = Math.round(top + row * cellHeight)
      const y1 = Math.min(Math.round(top + (row + 1) * cellHeight), height)
      let count = 0
      let figure = 0
      let depthSum = 0
      let fill = 0
      let fillCount = 0
      let line = 0
      for (let y = y0; y < y1; y++) {
        for (let x = x0; x < x1; x++) {
          count++
          const i = y * width + x
          if (!depth[i]) continue
          figure++
          depthSum += depth[i]
          if (ink[i] < LINE) {
            fill += ink[i]
            fillCount++
          } else if (depth[i] > inside) line++
        }
      }
      const cell = {
        cover: count ? figure / count : 0,
        depth: figure ? depthSum / figure : 0,
        fill: fillCount ? fill / fillCount : 0,
        line: count ? line / count : 0
      }
      if (cell.cover >= 0.5) deepest = Math.max(deepest, cell.depth)
      cells.push(cell)
    }
  }

  const lines = []
  for (let row = 0; row < rows; row++) {
    let text = ''
    for (let col = 0; col < cols; col++) {
      const cell = cells[row * cols + col]
      if (cell.cover < 0.12) {
        text += ' '
        continue
      }
      const volume = 0.18 + 0.82 * Math.min(cell.depth / deepest, 1) ** 0.6
      const tone = 0.7 + 0.3 * Math.min(cell.fill / DARKEST_FILL, 1)
      const body = cell.cover * volume * tone
      // A line through half a cell stands well above the fill around it.
      const level = Math.min(body + 0.45 * Math.min(cell.line * 2.2, 1), 1)
      text += ramp[Math.max(1, Math.min(ramp.length - 1, Math.round(level * (ramp.length - 1))))]
    }
    lines.push(text.replace(/\s+$/, ''))
  }
  while (lines.length && !lines[0]) lines.shift()
  while (lines.length && !lines.at(-1)) lines.pop()
  const indent = Math.min(...lines.filter(Boolean).map((line) => line.length - line.trimStart().length))
  return lines.map((line) => line.slice(indent)).join('\n')
}

const pictures = new Map()
function read(file) {
  if (!pictures.has(file)) {
    const picture = readLuminance(join(source, file))
    for (const box of frowns[file] ?? []) flipBox(picture, box)
    pictures.set(file, picture)
  }
  return pictures.get(file)
}

const result = {}
for (const drawing of drawings) {
  const picture = read(drawing.file)
  const region = { x: 0, y: 0, width: picture.width, height: picture.height }
  if (drawing.cell !== undefined) {
    const row = Math.floor(drawing.cell / 3)
    region.width = Math.floor(picture.width / 3)
    region.x = (drawing.cell % 3) * region.width
    region.y = FACE_ROWS[row]
    region.height = FACE_ROWS[row + 1] - region.y
  }
  // The pictures draw one even line, about this many pixels thick.
  const thickness = Math.round(picture.width / 130)
  const image = inkOf(picture, region)
  if (drawing.closeNeck) closeNeck(image, thickness)
  const text = toCharacters(image, drawing, thickness)
  if (drawing.group === drawing.name) result[drawing.name] = text
  else (result[drawing.group] ??= {})[drawing.name] = text
  if (print === drawing.name || print === 'all') console.log(`\n--- ${drawing.name}\n${text}`)
}

if (!print) {
  writeFileSync(
    output,
    `// Generated by scripts/bytebite-ascii.mjs from the raw pictures. Do not edit.\n\n/** Drawings in characters: ByteBite swimming, ByteBite's faces, and each member of the crew. */\nexport const bytebiteAscii = ${JSON.stringify(result, null, 2)} as const\n`
  )
  console.log(`${drawings.length} drawings written`)
}
