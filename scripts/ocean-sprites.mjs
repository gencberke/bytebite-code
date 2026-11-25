// Draws the swimmers of the ocean scene (GEN-271, prototype) as one sheet of small pictures.
//
// Each swimmer is a silhouette from above in body coordinates, like the hammerhead: s runs along
// the body from the tail (0) to the head (1), n is lateral. A picture holds, for each point, how
// deep in the silhouette it lies (0 outside, 255 at the thickest part), so the scene can shade a
// swimmer denser toward its middle the way the ASCII hammerhead is shaded.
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
const swimmers = { hammerhead: silhouette(), manta: manta(), turtle: turtle(), fish: fish() }

function inside(polygon, x, y) {
  let hit = false
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i]
    const [xj, yj] = polygon[j]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit
  }
  return hit
}

/** How deep each pixel lies in the shape, from 0 outside to 255 at its thickest part. */
function depthPicture(shape) {
  const covered = new Uint8Array(SIZE * SIZE)
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const s = ORIGIN_S + ((x + 0.5) / SIZE) * EXTENT
      const n = ORIGIN_N + ((y + 0.5) / SIZE) * EXTENT
      const eye = shape.eyes.some((e) => (e.s - s) ** 2 + (e.n - n) ** 2 < e.r ** 2)
      if (!eye && shape.polygons.some((polygon) => inside(polygon, s, n))) covered[y * SIZE + x] = 1
    }
  }
  // Distance to the nearest pixel outside, in two sweeps: down and right, then up and left.
  const depth = new Float32Array(SIZE * SIZE)
  for (let i = 0; i < depth.length; i++) depth[i] = covered[i] ? 1e9 : 0
  const at = (x, y) => (x < 0 || y < 0 || x >= SIZE || y >= SIZE ? 0 : depth[y * SIZE + x])
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++)
      depth[y * SIZE + x] = Math.min(
        depth[y * SIZE + x],
        at(x - 1, y) + 1,
        at(x, y - 1) + 1,
        at(x - 1, y - 1) + Math.SQRT2,
        at(x + 1, y - 1) + Math.SQRT2
      )
  for (let y = SIZE - 1; y >= 0; y--)
    for (let x = SIZE - 1; x >= 0; x--)
      depth[y * SIZE + x] = Math.min(
        depth[y * SIZE + x],
        at(x + 1, y) + 1,
        at(x, y + 1) + 1,
        at(x + 1, y + 1) + Math.SQRT2,
        at(x - 1, y + 1) + Math.SQRT2
      )
  const deepest = depth.reduce((most, value) => Math.max(most, value), 0)
  return Uint8Array.from(depth, (value) => Math.round((255 * value) / deepest))
}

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

/** Writes an 8-bit gray PNG. */
function writeGray(path, width, height, pixels) {
  const raw = Buffer.alloc((width + 1) * height)
  for (let y = 0; y < height; y++)
    Buffer.from(pixels.subarray(y * width, (y + 1) * width)).copy(raw, y * (width + 1) + 1)
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header[8] = 8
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
const sheet = new Uint8Array(SIZE * names.length * SIZE)
names.forEach((name, index) => {
  const picture = depthPicture(swimmers[name])
  for (let y = 0; y < SIZE; y++)
    sheet.set(picture.subarray(y * SIZE, (y + 1) * SIZE), y * SIZE * names.length + index * SIZE)
})

const assets = fileURLToPath(new URL('../apps/desktop/src/assets/brand/', import.meta.url))
mkdirSync(assets, { recursive: true })
writeGray(`${assets}ocean-sprites.png`, SIZE * names.length, SIZE, sheet)

writeFileSync(
  fileURLToPath(new URL('../apps/desktop/src/components/brand/ocean-sprites.ts', import.meta.url)),
  `// Generated by scripts/ocean-sprites.mjs. Do not edit by hand.
import sheet from '@/assets/brand/ocean-sprites.png'

/**
 * The ocean scene's swimmers on one sheet, each from above with its head to the right. A pixel
 * holds how deep in the silhouette it lies. \`place\` is a swimmer's place on the sheet; a picture
 * covers the body from \`originS\` along it and \`originN\` across it, over \`extent\` body lengths.
 */
export const oceanSprites = {
  sheet,
  count: ${names.length},
  place: { ${names.map((name, index) => `${name}: ${index}`).join(', ')} },
  originS: ${ORIGIN_S},
  originN: ${ORIGIN_N},
  extent: ${EXTENT}
} as const
`
)
console.log(`${names.join(', ')}: ${SIZE * names.length}×${SIZE}`)
