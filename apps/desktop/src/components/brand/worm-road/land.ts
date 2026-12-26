// The sand and rock of Worm Road, laid once for each size of the window. A dune has a sharp crest, a
// winding ridge that comes down from its peak toward the viewer, a dark slope on the far side of that
// ridge and wind ripples on the near one. Rock is layered, lit from the left, and throws a shadow.
import type { CellCanvas } from '../cell-canvas'
import { chance, clamp, ease, mix, swell, wrap } from './curves'
import type { Ground } from './worm'

/** How much of the figures' color sand and rock take; the rest is the field's. */
const SAND = 0.3
const CREST = 0.75
const ROCK = 0.5

export type Dune = {
  /** Where its peak stands, how far it runs up to it and falls away behind it, and its height. */
  x: number
  left: number
  right: number
  height: number
}

/** The sand's line across the picture, for every column a worm or walker may reach. */
export function groundOf(cols: number, base: number, dunes: Dune[], seed: number): Ground {
  const margin = 120
  const line = Float32Array.from({ length: cols + 2 * margin }, (_, i) => {
    const x = i - margin
    let height = 0
    for (const dune of dunes) {
      const up = (x - dune.x + dune.left) / dune.left
      const down = (x - dune.x) / dune.right
      // A long back that steepens to a knife edge, then a hollow slip face.
      const share = up <= 0 || down >= 1 ? 0 : up < 1 ? mix(ease(up), up ** 1.6, 0.55) : (1 - down) ** 1.7
      height = Math.max(height, share * dune.height)
    }
    return base - height - 1.6 * swell(x / 46, seed) - 0.4 * swell(x / 13, seed + 1)
  })
  return (x) => line[Math.max(0, Math.min(line.length - 1, Math.round(x) + margin))]!
}

const DENSITY = '.:=+%#'
const dense = (share: number) => DENSITY.charAt(Math.min(5, Math.floor(clamp(share) * 6)))

export type SandLook = { ink: number; seed: number; reach: number; below: number }

/** Lays one lane of sand from its crest down. `below` rows of it hide what is behind. */
export function laySand(land: CellCanvas, ground: Ground, dunes: Dune[], { ink, seed, reach, below }: SandLook) {
  for (let x = 0; x < land.cols; x++) {
    const crest = ground(x)
    const top = Math.floor(crest)
    const slope = (ground(x + 2) - ground(x - 2)) / 4
    for (let y = top + 1; y <= top + below; y++) land.lay(x, y, '$')
    const over = crest - top
    const line = slope < -0.4 ? '/' : slope > 0.4 ? '\\' : over < 0.36 ? '"' : over < 0.7 ? '-' : '_'
    land.lay(x, top, line, ink * 0.92, CREST)
    const dune = dunes.reduce((nearest, next) =>
      Math.abs(x - next.x - next.right * 0.3) < Math.abs(x - nearest.x - nearest.right * 0.3) ? next : nearest
    )
    const peak = ground(dune.x)
    const deepest = Math.min(below, Math.round(reach + dune.height * 0.55))
    for (let d = 1; d <= deepest; d++) {
      const y = top + d
      const fall = y + 0.5 - peak
      // The ridge winds down from the peak.
      const ridgeAt = (rows: number) =>
        dune.x + clamp(rows / 3) * (3 + dune.height * 0.22) * Math.sin(rows * 0.4 + dune.x) + rows * 1.15
      const ridge = ridgeAt(fall)
      const beyond = x - ridge
      const share = d / (deepest + 1)
      const grain = chance(x, y * 3 + seed)
      if (fall > 0.5 && Math.abs(beyond) < 0.6) {
        const bend = ridgeAt(fall + 1) - ridge
        land.lay(x, y, bend > 0.7 ? '\\' : bend < -0.7 ? '/' : '|', ink * (1 - share * 0.8), CREST)
        continue
      }
      const span = dune.right * (1.05 + fall * 0.03)
      if (beyond > 0 && beyond < span) {
        // The dark slope: deepest under the crest and along the ridge.
        const shade = (1 - beyond / span) ** 0.75 * (1 - share) ** 0.9 + (grain - 0.5) * 0.12
        if (shade > 0.1) land.lay(x, y, dense(shade * 0.92), ink * (0.16 + 0.4 * shade), SAND)
      } else {
        // Ripples follow the crest, wider apart and fainter further down.
        const row = d + 0.9 * Math.sin(x / 9 + seed + d)
        const run = swell(x / 6 + seed * 9, y)
        if (Math.floor(row) % 2 === 1 && run > 0.34)
          land.lay(x, y, run > 0.72 ? '~' : run > 0.5 ? '-' : '.', ink * 0.42 * (1 - share), SAND)
        else if (grain > 0.985) land.lay(x, y, '.', ink * 0.45, SAND)
      }
    }
  }
}

type RockLook = { ink?: number; seed?: number }

/** One cell of layered rock. Its face is cut into pillars, each lit on its left and dark on its right. */
function layered(c: number, r: number, across: number, seed: number) {
  const bent = c + r * 0.18
  const pillar = Math.floor(bent / 8 + swell(bent / 11, seed))
  const start = pillar * 8
  const within = clamp((bent + 8 * swell(bent / 11, seed) - start) / 8)
  const shade = 0.62 * across + 0.42 * within - 0.2
  if (within > 0.88 && across > 0.12) return { character: '|', share: 0.45 + 0.3 * across }
  if ((r + Math.floor(swell(c / 12, seed + 2) * 3)) % 5 === 4)
    return { character: across < 0.45 ? '-' : '=', share: 0.34 + 0.3 * across }
  return shade < 0.1 ? undefined : { character: dense(shade), share: 0.24 + 0.42 * clamp(shade) }
}

/** The shadow rock throws along the sand, away from the light, and the rubble at its foot. */
function throwShadow(land: CellCanvas, x: number, ground: Ground, length: number, ink: number, seed: number) {
  for (let c = 0; c < length; c++) {
    const deep = 3.4 * (1 - c / length)
    for (let r = 0; r <= deep; r++) {
      const y = ground(x + c) + r + c * 0.05
      const shade = (1 - c / length) * 0.75 - r * 0.08 + (chance(c, r + seed) - 0.5) * 0.2
      if (shade > 0.08) land.lay(x + c, y, dense(shade), ink * (0.3 + 0.3 * shade), SAND)
    }
  }
  for (let c = 0; c < 9; c++)
    if (chance(c, seed + 9) > 0.35)
      land.lay(x + c * 1.6 - 5, ground(x + c) + chance(c, seed) * 1.4, chance(c, 3) > 0.5 ? 'o' : ',', ink * 0.7, ROCK)
}

/** A butte `wide` columns across with its middle at `x`, stepped at the shoulders. */
export function layButte(
  land: CellCanvas,
  x: number,
  ground: Ground,
  wide: number,
  high: number,
  { ink = 0.95, seed = 1 }: RockLook = {}
) {
  const left = Math.round(x - wide / 2)
  const top = (c: number) => {
    if (c < 0 || c >= wide) return 0
    const inside = Math.min(c + 1, wide - c) + chance(Math.floor(c / 3), seed) * 2
    const shoulder = inside < 3 ? 0.3 : inside < 6 ? 0.66 : 1
    const steps = Math.floor(swell(c / 7, seed + 4) * 3) / 3
    return Math.max(1, Math.round(high * shoulder * (0.86 + 0.14 * steps)))
  }
  throwShadow(land, left + wide - 1, ground, high * 2.4, ink, seed)
  for (let c = 0; c < wide; c++) {
    const foot = Math.round(ground(left + c))
    const height = top(c)
    for (let r = 0; r < height; r++) {
      const openLeft = r >= top(c - 1)
      const openRight = r >= top(c + 1)
      if (r === height - 1) land.lay(left + c, foot - r, openLeft || openRight ? '.' : '_', ink, CREST)
      else if (openLeft) land.lay(left + c, foot - r, r % 3 === 1 ? '(' : '/', ink, CREST)
      else if (openRight) land.lay(left + c, foot - r, r % 3 === 1 ? ')' : '\\', ink, CREST)
      else {
        const cell = layered(c, r, c / wide, seed)
        land.lay(left + c, foot - r, cell?.character ?? '$', ink * (cell?.share ?? 0), ROCK)
      }
    }
  }
}

/** A natural arch: its opening is `opening` of its width, and what is behind shows through it. */
export function layArch(
  land: CellCanvas,
  x: number,
  ground: Ground,
  wide: number,
  high: number,
  { ink = 0.95, seed = 1 }: RockLook = {}
) {
  const left = Math.round(x - wide / 2)
  const foot = Math.round(ground(x))
  const inside = (c: number, r: number) => {
    const u = ((c + 0.5) / wide) * 2 - 1
    const v = (r + 0.5) / high
    if (Math.abs(u) > 1 || v < 0) return false
    const rough = (swell(c / 5, seed) - 0.5) * 0.1
    if (v > (1 - Math.abs(u) ** 3.2) * 0.96 + rough) return false
    // The opening sits a little to the lit side.
    return ((u + 0.06) / 0.62) ** 2 + (v / (0.66 + rough)) ** 2 > 1
  }
  throwShadow(land, left + wide - 2, ground, high * 2, ink, seed)
  for (let r = 0; r < high; r++)
    for (let c = 0; c < wide; c++) {
      if (!inside(c, r)) continue
      const up = !inside(c, r + 1)
      const down = r > 0 && !inside(c, r - 1)
      const openLeft = !inside(c - 1, r)
      const openRight = !inside(c + 1, r)
      const y = foot - r
      if (up) land.lay(left + c, y, openLeft ? '.' : openRight ? '.' : '_', ink, CREST)
      else if (down) land.lay(left + c, y, '"', ink * 0.9, CREST)
      else if (openLeft) land.lay(left + c, y, r % 3 === 1 ? '(' : '|', ink, CREST)
      else if (openRight) land.lay(left + c, y, r % 3 === 1 ? ')' : '|', ink, CREST)
      else {
        const cell = layered(c, r, c / wide, seed)
        land.lay(left + c, y, cell?.character ?? '$', ink * (cell?.share ?? 0), ROCK)
      }
    }
}

/** The ringed moon, low over the horizon, lit from the left. `radius` is in rows. */
export function layMoon(land: CellCanvas, x: number, y: number, radius: number) {
  const high = Math.ceil(radius)
  for (let r = -high; r <= high; r++)
    for (let c = -high * 2; c <= high * 2; c++) {
      const px = c / 2 / radius
      const py = r / radius
      const off = Math.hypot(px, py)
      if (off >= 1) continue
      const light = -px * 0.7 - py * 0.35 + 0.55 * Math.sqrt(1 - off * off) + (chance(c, r) - 0.5) * 0.1
      const crater = swell(c / 5 + r * 0.7, 91) > 0.74 && light > 0.3
      const character =
        light < 0.12 ? (off > 0.94 ? '.' : '$') : light < 0.34 ? '.' : light < 0.62 || crater ? ':' : '+'
      land.lay(x + c, y + r, character, 0.34 + 0.34 * clamp(light), 0.5)
    }
  // One thin ring, behind the moon above and before it below, with a clear gap around it.
  for (const pass of ['gap', 'ring'] as const)
    for (let i = 0; i < 480; i++) {
      const angle = (i / 480) * 2 * Math.PI
      const px = Math.cos(angle) * 1.8
      const py = Math.sin(angle) * 0.26 - px * 0.2
      if (Math.hypot(px, py) < 1 && Math.sin(angle) < 0) continue
      const [atX, atY] = [x + px * radius * 2, y + py * radius]
      if (pass === 'ring') land.lay(atX, atY, '-', 0.7, CREST)
      else if (Math.hypot(px, py) < 1) for (const near of [-1, 1]) land.lay(atX, atY + near, '$')
    }
}

/** Stars over the first `rows` rows; `twinkle` moves on every so often. */
export function drawStars(cells: CellCanvas, rows: number, time: number) {
  for (let i = 0; i < cells.cols * 0.2; i++) {
    const glow = 0.22 + 0.4 * Math.abs(Math.sin(time * 0.5 + i))
    cells.put(chance(i, 1) * cells.cols, chance(i, 2) * rows, chance(i, 3) > 0.86 ? '+' : '.', glow, 0.6)
  }
}

/** Sand the wind takes off a peak: long, thin and thinning out. */
export function drawPlume(cells: CellCanvas, x: number, y: number, time: number, wind: number, ink: number) {
  const count = Math.round(12 + 16 * wind)
  for (let i = 0; i < count; i++) {
    const age = wrap(time * (0.24 + 0.14 * wind) + chance(i, x), 1)
    const along = age * (16 + 26 * wind) * (0.7 + 0.5 * chance(i, 4))
    const lift = along * 0.09 * (chance(i, 5) - 0.2) + Math.sin(age * 6 + i) * 0.5
    cells.put(x + along, y - 0.6 - lift, age < 0.35 ? '~' : age < 0.7 ? '-' : '.', ink * 0.8 * (1 - age), SAND)
  }
}

/** Dust that hangs in a valley and drifts along it, faster in a gust. */
export function drawHaze(cells: CellCanvas, ground: Ground, rise: number, time: number, wind: number, seed: number) {
  const streaks = Math.ceil(cells.cols / 75)
  for (let i = 0; i < streaks; i++) {
    const length = 10 + 18 * chance(i, seed)
    const span = cells.cols + 60
    // The wind only ever adds way, so a gust never pulls a streak back.
    const x = wrap(chance(i, seed + 1) * span + time * (0.8 + chance(i, seed + 2)), span) - 30
    const high = 1 + rise * chance(i, seed + 3)
    for (let c = 0; c < length; c++) {
      const fade = Math.sin((c / length) * Math.PI)
      if (chance(c + i * 31, seed) > 0.32)
        cells.put(x + c, ground(x + c) - high, c % 5 ? '-' : '~', (0.16 + 0.22 * wind) * fade, SAND)
    }
  }
}
