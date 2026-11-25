// Draws the swimmers of the ocean scene (GEN-271, GEN-272) as one sheet of small pictures.
//
// Each swimmer is a silhouette from above in body coordinates, like the hammerhead: s runs along
// the body from the tail (0) to the head (1), n is lateral. A picture holds, for each point, its
// signed distance to the outline in red (above the middle inside, below it outside) and the
// direction out of the body there in green (along s) and blue (along n). The scene shades a
// swimmer denser toward its middle from the distance, and draws the cells on its outline as
// strokes that follow the outline's direction.
//
// Writes apps/desktop/src/assets/brand/ocean-sprites.png and
// apps/desktop/src/components/brand/ocean-sprites.ts. Run: node scripts/ocean-sprites.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { deflateSync } from 'node:zlib'
import { bezier, catmullRom, mirror, silhouette } from './hammerhead-silhouette.mjs'

// A picture covers s from ORIGIN_S and n from ORIGIN_N over EXTENT body lengths, in SIZE pixels.
const SIZE = 128
const ORIGIN_S = -0.05
const ORIGIN_N = -0.55
const EXTENT = 1.1
/** How far, in body lengths, the stored distance reaches either side of the outline. */
const REACH = 0.25

const both = (polygon) => [polygon, mirror(polygon)]

function ellipse([s, n], rs, rn, steps = 32) {
  return Array.from({ length: steps }, (_, k) => {
    const a = (2 * Math.PI * k) / steps
    return [s + rs * Math.cos(a), n + rn * Math.sin(a)]
  })
}

function manta() {
  // One wing: the leading edge sweeps out from the head, the trailing edge curves back to the tail.
  const wing = [...bezier([0.92, 0], [0.9, 0.3], [0.52, 0.5]), ...bezier([0.52, 0.5], [0.45, 0.2], [0.28, 0]).slice(1)]
  const horn = [
    [0.88, 0.05],
    [1, 0.075],
    [1, 0.115],
    [0.88, 0.125]
  ]
  const tail = [
    [0.3, 0.014],
    [0, 0],
    [0.3, -0.014]
  ]
  return { polygons: [[...wing, ...mirror(wing)], ...both(horn), tail], eyes: [] }
}

function turtle() {
  const front = [
    ...bezier([0.66, 0.13], [0.72, 0.36], [0.5, 0.44]),
    ...bezier([0.5, 0.44], [0.6, 0.28], [0.56, 0.16]).slice(1)
  ]
  const rear = [
    ...bezier([0.3, 0.12], [0.2, 0.2], [0.14, 0.24]),
    ...bezier([0.14, 0.24], [0.22, 0.14], [0.28, 0.08]).slice(1)
  ]
  return {
    polygons: [ellipse([0.5, 0], 0.24, 0.19), ellipse([0.8, 0], 0.07, 0.055), ...both(front), ...both(rear)],
    eyes: []
  }
}

function fish() {
  const profile = catmullRom(
    [
      [0.25, 0.004],
      [0.35, 0.07],
      [0.55, 0.11],
      [0.75, 0.09],
      [0.92, 0.03],
      [0.97, 0.002]
    ],
    6
  )
  const tail = [
    [0.3, 0],
    [0.08, 0.12],
    [0.14, 0],
    [0.08, -0.12]
  ]
  return { polygons: [[...profile, ...mirror(profile)], tail], eyes: [] }
}

/** The order is the order on the sheet; the generated module names each place. */
// The hammerhead's hammer is wider and deeper than the sketch's build, so it reads as a hammer
// across the body at the scene's sizes rather than as an arrowhead; the body keeps its width.
const swimmers = {
  hammerhead: silhouette({ span: 0.22, chordScale: 1.4, eyeR: 0.014 }),
  manta: manta(),
  turtle: turtle(),
  fish: fish()
}

function inside(polygon, x, y) {
  let hit = false
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i]
    const [xj, yj] = polygon[j]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit
  }
  return hit
}

const FAR = 1e20

/** Squared distance along one line to the nearest zero of `f`, in place (Felzenszwalb, Huttenlocher). */
function transformLine(f, length, v, z, out) {
  let k = 0
  v[0] = 0
  z[0] = -FAR
  z[1] = FAR
  for (let q = 1; q < length; q++) {
    let s = (f[q] + q * q - (f[v[k]] + v[k] * v[k])) / (2 * q - 2 * v[k])
    while (s <= z[k]) {
      k--
      s = (f[q] + q * q - (f[v[k]] + v[k] * v[k])) / (2 * q - 2 * v[k])
    }
    k++
    v[k] = q
    z[k] = s
    z[k + 1] = FAR
  }
  k = 0
  for (let q = 0; q < length; q++) {
    while (z[k + 1] < q) k++
    out[q] = (q - v[k]) ** 2 + f[v[k]]
  }
}

/** Exact distance, in pixels, from every pixel to the nearest pixel where `mask` equals `target`. */
function distanceTo(mask, target) {
  const grid = Float64Array.from(mask, (value) => (value === target ? 0 : FAR))
  const line = new Float64Array(SIZE)
  const out = new Float64Array(SIZE)
  const v = new Int32Array(SIZE)
  const z = new Float64Array(SIZE + 1)
  for (let x = 0; x < SIZE; x++) {
    for (let y = 0; y < SIZE; y++) line[y] = grid[y * SIZE + x]
    transformLine(line, SIZE, v, z, out)
    for (let y = 0; y < SIZE; y++) grid[y * SIZE + x] = out[y]
  }
  for (let y = 0; y < SIZE; y++) {
    transformLine(grid.subarray(y * SIZE, (y + 1) * SIZE), SIZE, v, z, out)
    grid.set(out, y * SIZE)
  }
  return grid.map(Math.sqrt)
}

/**
 * The shape's signed distance in body lengths (positive inside) and the unit direction out of the
 * body, along s and along n, for every pixel; and the largest distance inside.
 */
function distancePicture(shape) {
  const covered = new Uint8Array(SIZE * SIZE)
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const s = ORIGIN_S + ((x + 0.5) / SIZE) * EXTENT
      const n = ORIGIN_N + ((y + 0.5) / SIZE) * EXTENT
      const eye = shape.eyes.some((e) => (e.s - s) ** 2 + (e.n - n) ** 2 < e.r ** 2)
      if (!eye && shape.polygons.some((polygon) => inside(polygon, s, n))) covered[y * SIZE + x] = 1
    }
  }
  // The outline runs between pixels, half a pixel from the centers on either side.
  const toOutside = distanceTo(covered, 0)
  const toInside = distanceTo(covered, 1)
  const unit = EXTENT / SIZE
  // Outside, the scene needs the distance and direction only within half a character cell of the
  // outline, which for the smallest swimmer is well inside REACH; past it they are left out, so
  // the sheet stays small.
  const distance = Float64Array.from(covered, (inner, i) =>
    inner ? (toOutside[i] - 0.5) * unit : -Math.min((toInside[i] - 0.5) * unit, REACH)
  )
  const at = (x, y) => distance[Math.min(SIZE - 1, Math.max(0, y)) * SIZE + Math.min(SIZE - 1, Math.max(0, x))]
  const outS = new Float64Array(SIZE * SIZE)
  const outN = new Float64Array(SIZE * SIZE)
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      // Distance grows inward, so outward is against its slope.
      const ds = at(x - 1, y) - at(x + 1, y)
      const dn = at(x, y - 1) - at(x, y + 1)
      const length = Math.hypot(ds, dn)
      if (length === 0 || distance[y * SIZE + x] <= -REACH) continue
      outS[y * SIZE + x] = ds / length
      outN[y * SIZE + x] = dn / length
    }
  }
  return { distance, outS, outN, deepest: distance.reduce((most, value) => Math.max(most, value), 0) }
}

const byte = (unit) => Math.round(127.5 + 127.5 * Math.min(1, Math.max(-1, unit)))

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c
})

function chunk(type, body) {
  const out = Buffer.alloc(12 + body.length)
  out.writeUInt32BE(body.length, 0)
  out.write(type, 4, 'latin1')
  body.copy(out, 8)
  let c = -1
  for (const byte of out.subarray(4, 8 + body.length)) c = crcTable[(c ^ byte) & 255] ^ (c >>> 8)
  out.writeInt32BE(~c, 8 + body.length)
  return out
}

/** Writes an 8-bit RGB PNG from three bytes a pixel. */
function writeRgb(path, width, height, pixels) {
  const stride = width * 3
  // Each row is stored as its difference from the row above (filter 2), which smooth fields
  // compress to little.
  const raw = Buffer.alloc((stride + 1) * height)
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 2
    for (let x = 0; x < stride; x++)
      raw[y * (stride + 1) + 1 + x] = (pixels[y * stride + x] - (y ? pixels[(y - 1) * stride + x] : 0)) & 255
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header[8] = 8
  header[9] = 2
  writeFileSync(
    path,
    Buffer.concat([
      Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
      chunk('IHDR', header),
      chunk('IDAT', deflateSync(raw, { level: 9 })),
      chunk('IEND', Buffer.alloc(0))
    ])
  )
}

const names = Object.keys(swimmers)
const width = SIZE * names.length
const sheet = new Uint8Array(width * SIZE * 3)
const deepest = names.map((name, index) => {
  const picture = distancePicture(swimmers[name])
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const from = y * SIZE + x
      const to = (y * width + index * SIZE + x) * 3
      sheet[to] = byte(picture.distance[from] / REACH)
      sheet[to + 1] = byte(picture.outS[from])
      sheet[to + 2] = byte(picture.outN[from])
    }
  }
  return Number(picture.deepest.toFixed(4))
})

const assets = fileURLToPath(new URL('../apps/desktop/src/assets/brand/', import.meta.url))
mkdirSync(assets, { recursive: true })
writeRgb(`${assets}ocean-sprites.png`, width, SIZE, sheet)

writeFileSync(
  fileURLToPath(new URL('../apps/desktop/src/components/brand/ocean-sprites.ts', import.meta.url)),
  `// Generated by scripts/ocean-sprites.mjs. Do not edit by hand.

/**
 * The ocean scene's swimmers on one sheet, each from above with its head to the right. A pixel
 * holds its signed distance to the outline in red, from \`-reach\` to \`reach\` body lengths and
 * positive inside, and the direction out of the body in green (along it) and blue (across it).
 * \`place\` is a swimmer's place on the sheet; a picture covers the body from \`originS\` along it
 * and \`originN\` across it, over \`extent\` body lengths. \`deepest\` is each picture's largest
 * distance inside, in body lengths, in sheet order.
 */
export const oceanSprites = {
  // A URL Vite resolves to the bundled sheet, and that a test can import without loading the file.
  sheet: new URL('../../assets/brand/ocean-sprites.png', import.meta.url).href,
  count: ${names.length},
  place: { ${names.map((name, index) => `${name}: ${index}`).join(', ')} },
  originS: ${ORIGIN_S},
  originN: ${ORIGIN_N},
  extent: ${EXTENT},
  reach: ${REACH},
  deepest: [${deepest.join(', ')}]
} as const
`
)
console.log(`${names.join(', ')}: ${width}×${SIZE}, deepest ${deepest.join(', ')}`)
