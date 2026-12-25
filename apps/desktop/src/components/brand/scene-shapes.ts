// Draws a scene's shapes as one sheet of small pictures for the renderer. A picture holds, for each
// point, its signed distance to the outline in red (from -REACH to REACH body lengths, positive
// inside) and the direction out of the body there in green (along it) and blue (across it), and
// its tone in alpha. The renderer shades a figure denser toward its middle from the distance, and draws the cells on its
// outline as strokes that follow the outline's direction.
import type { ScenePart } from './scene-definition'

/** A picture covers the body from ORIGIN_S along it and ORIGIN_N across it, over EXTENT, in SIZE pixels. */
export const SIZE = 128
export const ORIGIN_S = -0.05
export const ORIGIN_N = -0.55
export const EXTENT = 1.1
/** How far, in body lengths, the stored distance reaches either side of the outline. */
export const REACH = 0.25
/** The alpha of a tone of 1, the body's own shading. */
export const PLAIN_TONE = 127

export type ShapeSheet = {
  /** Four bytes a pixel, the pictures side by side in the scene's order. */
  pixels: Uint8Array
  width: number
  /** Each picture's largest distance inside, in body lengths. */
  deepest: number[]
}

function insidePolygon(points: readonly (readonly [number, number])[], x: number, y: number) {
  let hit = false
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    const [xi, yi] = points[i]!
    const [xj, yj] = points[j]!
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit
  }
  return hit
}

function nearLine(points: readonly (readonly [number, number])[], reach: number, x: number, y: number) {
  for (let i = 1; i < points.length; i++) {
    const [ax, ay] = points[i - 1]!
    const [bx, by] = points[i]!
    const [dx, dy] = [bx - ax, by - ay]
    const t = Math.min(1, Math.max(0, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)))
    if ((x - ax - t * dx) ** 2 + (y - ay - t * dy) ** 2 < reach * reach) return true
  }
  return false
}

function covers(part: ScenePart, x: number, y: number) {
  if (part.kind === 'polygon') return insidePolygon(part.points, x, y)
  if (part.kind === 'line') return nearLine(part.points, part.width / 2, x, y)
  return ((x - part.center[0]) / part.radius[0]) ** 2 + ((y - part.center[1]) / part.radius[1]) ** 2 < 1
}

/** The first and last pixel a part can cover along one axis. */
function span(part: ScenePart, axis: 0 | 1): [number, number] {
  const origin = axis ? ORIGIN_N : ORIGIN_S
  let least: number
  let most: number
  if (part.kind === 'ellipse') {
    least = part.center[axis] - part.radius[axis]
    most = part.center[axis] + part.radius[axis]
  } else {
    const around = part.kind === 'line' ? part.width / 2 : 0
    const places = part.points.map((point) => point[axis])
    least = Math.min(...places) - around
    most = Math.max(...places) + around
  }
  const pixel = (place: number) => Math.min(SIZE - 1, Math.max(0, Math.floor(((place - origin) / EXTENT) * SIZE)))
  return [pixel(least), pixel(most)]
}

/** Which pixels the shape fills and each one's tone, painting its parts in order. */
function paint(parts: ScenePart[]) {
  const covered = new Uint8Array(SIZE * SIZE)
  const tones = new Uint8Array(SIZE * SIZE).fill(PLAIN_TONE)
  for (const part of parts) {
    const [left, right] = span(part, 0)
    const [top, bottom] = span(part, 1)
    for (let y = top; y <= bottom; y++) {
      const n = ORIGIN_N + ((y + 0.5) / SIZE) * EXTENT
      for (let x = left; x <= right; x++) {
        if (!covers(part, ORIGIN_S + ((x + 0.5) / SIZE) * EXTENT, n)) continue
        const to = y * SIZE + x
        if (part.tone === undefined) {
          covered[to] = part.cut ? 0 : 1
          tones[to] = PLAIN_TONE
        } else if (covered[to]) tones[to] = Math.round(part.tone * PLAIN_TONE)
      }
    }
  }
  return { covered, tones }
}

const FAR = 1e20

/** Squared distance along one line to the nearest zero of `f` (Felzenszwalb, Huttenlocher). */
function transformLine(f: Float64Array, v: Int32Array, z: Float64Array, out: Float64Array) {
  const crossing = (q: number, p: number) => (f[q]! + q * q - (f[p]! + p * p)) / (2 * q - 2 * p)
  let k = 0
  v[0] = 0
  z[0] = -FAR
  z[1] = FAR
  for (let q = 1; q < SIZE; q++) {
    let s = crossing(q, v[k]!)
    while (s <= z[k]!) {
      k--
      s = crossing(q, v[k]!)
    }
    k++
    v[k] = q
    z[k] = s
    z[k + 1] = FAR
  }
  k = 0
  for (let q = 0; q < SIZE; q++) {
    while (z[k + 1]! < q) k++
    out[q] = (q - v[k]!) ** 2 + f[v[k]!]!
  }
}

/** Exact distance, in pixels, from every pixel to the nearest pixel where `mask` equals `target`. */
function distanceTo(mask: Uint8Array, target: 0 | 1) {
  const grid = Float64Array.from(mask, (value) => (value === target ? 0 : FAR))
  const line = new Float64Array(SIZE)
  const out = new Float64Array(SIZE)
  const v = new Int32Array(SIZE)
  const z = new Float64Array(SIZE + 1)
  for (let x = 0; x < SIZE; x++) {
    for (let y = 0; y < SIZE; y++) line[y] = grid[y * SIZE + x]!
    transformLine(line, v, z, out)
    for (let y = 0; y < SIZE; y++) grid[y * SIZE + x] = out[y]!
  }
  for (let y = 0; y < SIZE; y++) {
    transformLine(grid.subarray(y * SIZE, (y + 1) * SIZE), v, z, out)
    grid.set(out, y * SIZE)
  }
  return grid.map(Math.sqrt)
}

const byte = (unit: number) => Math.round(127.5 + 127.5 * Math.min(1, Math.max(-1, unit)))

export function drawShapes(shapes: ScenePart[][]): ShapeSheet {
  const width = SIZE * shapes.length
  const pixels = new Uint8Array(width * SIZE * 4)
  const unit = EXTENT / SIZE
  const deepest = shapes.map((parts, index) => {
    const { covered, tones } = paint(parts)
    // The outline runs between pixels, half a pixel from the centers on either side.
    const toOutside = distanceTo(covered, 0)
    const toInside = distanceTo(covered, 1)
    const distance = Float64Array.from(covered, (inner, i) =>
      inner ? (toOutside[i]! - 0.5) * unit : -Math.min((toInside[i]! - 0.5) * unit, REACH)
    )
    const at = (x: number, y: number) =>
      distance[Math.min(SIZE - 1, Math.max(0, y)) * SIZE + Math.min(SIZE - 1, Math.max(0, x))]!
    let most = 0
    for (let y = 0; y < SIZE; y++) {
      for (let x = 0; x < SIZE; x++) {
        const here = at(x, y)
        most = Math.max(most, here)
        // Distance grows inward, so outward is against its slope.
        const ds = at(x - 1, y) - at(x + 1, y)
        const dn = at(x, y - 1) - at(x, y + 1)
        const length = Math.hypot(ds, dn)
        const known = length > 0 && here > -REACH
        const to = (y * width + index * SIZE + x) * 4
        pixels[to] = byte(here / REACH)
        pixels[to + 1] = byte(known ? ds / length : 0)
        pixels[to + 2] = byte(known ? dn / length : 0)
        pixels[to + 3] = tones[y * SIZE + x]!
      }
    }
    return most
  })
  return { pixels, width, deepest }
}
