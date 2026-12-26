// The great ship. Its shadow slides over the whole desert and everyone runs; it lands on half the road,
// two small visitors step out, look around, find nothing to stay for and leave. Then everyone walks
// back to where they were. As in a visit, every step is a function of the event's own seconds.
import type { CellCanvas, Sprite } from '../cell-canvas'
import { chance, clamp, ease, mix, wrap } from './curves'
import { drawVisitor, GREAT_BRIDGE, GREAT_CHIMNEY, GREAT_DISH, GREAT_FIN, GREAT_LEG, PUFF } from './figures'
import type { Ground } from './worm'

/** From the first edge of the shadow until the last one is home again. */
export const GREAT_SECONDS = 104

const TOUCHES_DOWN = 22
const TAKES_OFF = 54
const HOMEWARD = 61

/** How far its hull stays above the sand, and where along it the ramp comes down. */
const CLEARANCE = 7
const DOOR = 46
const RAMP = 14

export type Fright = {
  x: number
  mood: 'calm' | 'flees' | 'gone' | 'returns'
  /** Which way they go. */
  dir: 1 | -1
}

/** Where someone who would be at `x` is, `t` seconds into the event. `id` keeps each one's own nerve. */
export function frightOf(t: number, x: number, id: number, cols: number): Fright {
  const calm: Fright = { x, mood: 'calm', dir: 1 }
  // The shadow comes from the right, so those on the right run first.
  const start = 2.6 + 3.2 * clamp(1 - x / cols) + 1.6 * chance(id, 41)
  if (t < start || t > GREAT_SECONDS) return calm
  const dir = chance(id, 43) > 0.5 ? 1 : -1
  const gap = Math.max(0, dir > 0 ? cols + 14 - x : x + 14)
  const back = HOMEWARD + 5 * chance(id, 47)
  if (t < back) {
    const run = (t - start) * Math.max(17, cols / 20)
    return run < gap ? { x: x + dir * run, mood: 'flees', dir } : { x, mood: 'gone', dir }
  }
  const left = gap - (t - back) * Math.max(9, cols / 28)
  return left > 0 ? { x: x + dir * left, mood: 'returns', dir: dir > 0 ? -1 : 1 } : calm
}

/** How hard the ship shakes the desert, from 0 to 1. */
export const tremblingAt = (t: number) =>
  Math.max(ease((t - 4) / 12) * (1 - ease((t - TOUCHES_DOWN) / 4)), ease((t - 52) / 3) * (1 - ease((t - 58) / 6)))

/** Grains that jump along one lane while the ship is near. */
export function drawTrembling(cells: CellCanvas, t: number, ground: Ground, lane: number) {
  const force = tremblingAt(t)
  if (force <= 0) return
  const beat = Math.floor(t * 7)
  for (let i = 0; i < cells.cols / 7; i++) {
    const x = chance(i, lane + beat) * cells.cols
    cells.put(x, ground(x) - 1 - 2.4 * force * chance(i, beat), i % 3 ? '.' : ':', 0.75 * force)
  }
}

type Site = {
  /** The column of its nose; the ship reaches to the right from there. */
  nose: number
  ground: Ground
  /** The first row the shadow may fall on: below it there is only sand. */
  horizon: number
}

export type GreatShip = {
  /** Falls on the bare land, before anyone is drawn. */
  drawShadow(cells: CellCanvas, t: number): void
  draw(cells: CellCanvas, t: number): void
}

/** Builds the ship for a grid of this size: about half as long as the road is wide. */
export function greatShip(cols: number, rows: number, { nose, ground, horizon }: Site): GreatShip {
  const length = Math.round(clamp(cols * 0.56, 90, 250))
  const tall = Math.round(clamp(rows * 0.12, 8, 18))
  const belly = Math.round(clamp(rows * 0.04, 3, 6))
  const hull = plates(length, tall, belly)
  const y = Math.round(ground(nose + length * 0.4))
  const middle = nose + length / 2

  /** How high it is over its place, and how far along. */
  const flight = (t: number) => {
    const down = 1 - ease((t - 10) / (TOUCHES_DOWN - 10))
    const away = clamp((t - TAKES_OFF) / 9) ** 2
    return { lift: down * (y + 6) + away * (y + tall + 24), along: down * 34 - away * cols * 0.45 }
  }

  return {
    drawShadow(cells, t) {
      if (t < 0 || t > 66) return
      const sand = rows - horizon
      // Vast while the ship is high; it draws together under the hull as that comes down.
      const near = ease((t - 11) / 11) * (1 - ease((t - TAKES_OFF) / 5))
      const high = t < 30 ? mix(cols * 2, cols * 0.55, ease(t / 10)) : mix(cols * 0.55, -cols * 1.3, ease((t - 55) / 9))
      const x = mix(high, middle, near)
      const row = mix(horizon + sand * 0.5, y + 3, near)
      const half = mix(cols * 0.95, length * 0.5, near)
      const deep = mix(sand * 0.66, 3.5, near)
      for (let r = Math.max(horizon, Math.ceil(row - deep)); r <= Math.min(rows - 1, row + deep); r++) {
        // Seen from above it is a long nose between two swept wings.
        const off = Math.abs(r - row) / deep
        const front = -1 + 1.35 * off ** 1.25
        const tail = 0.86 - (off < 0.16 ? 0.12 : 0) + (off > 0.5 ? 0.14 : 0)
        cells.shade(r, x + half * front, x + half * tail)
      }
    },

    draw(cells, t) {
      if (t < 9 || t > TAKES_OFF + 10) return
      const { lift, along } = flight(t)
      const x = nose + along
      const keel = y - CLEARANCE - lift
      const flies = lift > 0.6
      drawDust(cells, t, middle, length / 2, ground)

      const legs = [0.38, 0.6, 0.82]
      if (flies)
        for (const at of [0.2, 0.46, 0.74]) drawJet(cells, t, x + length * at, keel, Math.min(lift + CLEARANCE, 11))
      if (lift < 9) for (const at of legs) cells.stamp(GREAT_LEG, x + length * at, y - lift, { clear: true })
      if (!flies) drawRampAndTwo(cells, t, x, y, ground)

      const deck = keel - belly - tall
      for (const [i, at] of [0.44, 0.55, 0.66].entries()) {
        cells.stamp(GREAT_CHIMNEY, x + length * at, deck, { clear: true })
        for (let k = 0; k < 4; k++) {
          const age = wrap(t * 0.7 + k * 0.9 + i * 0.4, 3.6)
          cells.stamp(PUFF[Math.min(3, Math.floor(age))]!, x + length * at + 1 + age * 3, deck - 5 - age * 1.5, {
            ink: 0.8 - age * 0.18
          })
        }
      }
      cells.stamp(GREAT_BRIDGE, x + length * 0.3, deck, { clear: true })
      cells.stamp(GREAT_FIN, x + length * 0.885, deck + tall * 0.4, { clear: true })
      cells.stamp(GREAT_DISH[Math.floor(t * 1.5) % GREAT_DISH.length]!, x + length * 0.76, deck, { clear: true })
      cells.stamp(hull, x + length / 2, keel, { ink: 0.9 })
      // Lamps run along the belt.
      for (let i = 0; i < length / 18; i++)
        if ((Math.floor(t * 4) + i) % 4 === 0) cells.stamp(['(*)'], x + 12 + i * 18, keel - belly, { clear: true })
    }
  }
}

/** The hull as one sprite, nose to the left: riveted plates over a belt, and a ribbed belly under it. */
function plates(length: number, tall: number, belly: number): Sprite {
  const over = (c: number) => {
    const u = clamp(c / (length - 1))
    return tall * Math.min(1, u / 0.24) ** 0.55 * (1 - 0.82 * ease((u - 0.8) / 0.2))
  }
  const under = (c: number) => {
    const u = clamp(c / (length - 1))
    return belly * Math.min(1, u / 0.3) ** 0.7 * (1 - ease((u - 0.72) / 0.28)) + 0.6
  }
  const crest = (height: number, slope: number, rising: string, falling: string, flat: string) =>
    Math.abs(slope) > 0.42
      ? slope > 0
        ? rising
        : falling
      : flat.charAt(Math.min(2, Math.floor((height - Math.floor(height)) * 3)))
  const cell = (c: number, r: number) => {
    // Rows count up from the belt, or down from it.
    const up = tall - r
    if (up > 0) {
      const height = over(c)
      if (up > Math.ceil(height)) return ' '
      if (up === Math.ceil(height)) return crest(height, over(c + 1) - over(c - 1), '/', '\\', '_-"')
      if (up === 1) return c % 3 === 1 ? ':' : '='
      const tier = Math.floor((up - 2) / 4)
      const [line, along] = [(up - 2) % 4, c + tier * 7]
      if (along % 15 === 0) return '|'
      if (line === 3) return '-'
      if (line === 1 && tier % 2 === 0 && along % 5 === 2 && chance(Math.floor(along / 15), tier) > 0.25) return 'o'
      // Some plates are darker than others, and all of them toward the tail and the belt.
      const light =
        0.8 - (0.3 * c) / length - 0.25 * (1 - up / tall) + 0.35 * (chance(Math.floor(along / 15), tier + 9) - 0.5)
      return light > 0.7 ? '=' : light > 0.52 ? ':' : light > 0.3 ? '.' : '$'
    }
    const depth = under(c)
    if (-up >= Math.ceil(depth)) return ' '
    if (-up === Math.ceil(depth) - 1) return crest(1 - (depth % 1), under(c + 1) - under(c - 1), '\\', '/', '_-"')
    return c % 11 === 0 ? '|' : -up % 2 ? '%' : '#'
  }
  return Array.from({ length: tall + belly }, (_, r) => Array.from({ length }, (_, c) => cell(c, r)).join(''))
}

function drawJet(cells: CellCanvas, t: number, x: number, keel: number, long: number) {
  for (let r = 1; r <= long; r++) {
    const wide = 3 + r * 0.35
    for (let c = -wide; c <= wide; c++) {
      const flicker = chance(Math.round(c) + r * 9, Math.floor(t * 9))
      if (flicker > 0.25 + (r / long) * 0.5) cells.put(x + c, keel + r, flicker > 0.8 ? '|' : ':', 1 - (0.6 * r) / long)
    }
  }
}

/** Sand rolls away from under it both ways, when it lands and when it leaves. */
function drawDust(cells: CellCanvas, t: number, middle: number, half: number, ground: Ground) {
  for (const at of [TOUCHES_DOWN - 3.5, TAKES_OFF - 0.5])
    for (let i = 0; i < 34; i++) {
      const age = t - at - 2.4 * chance(i, 17)
      if (age <= 0 || age >= 5) continue
      const away = (i % 2 ? 1 : -1) * (half * (0.3 + 0.7 * chance(i, 18)) + age * (9 + 14 * chance(i, 19)))
      const x = middle + away
      cells.stamp(PUFF[Math.min(3, Math.floor(age))]!, x, ground(x) - age * (0.4 + chance(i, 20)), {
        ink: 0.85 - age * 0.15
      })
    }
}

/** The ramp under the nose, and the two who come down it. */
function drawRampAndTwo(cells: CellCanvas, t: number, x: number, y: number, ground: Ground) {
  const door = x + DOOR
  const foot = door - RAMP
  const open = ease((t - 24) / 1.6) * (1 - ease((t - 51.6) / 1.4))
  for (let i = 0; i < RAMP * open; i++) {
    const row = y - CLEARANCE + 1 + Math.floor(i / 2)
    cells.put(door - i, row, i % 2 ? '/' : '_')
    cells.put(door - i, row + 1, i % 2 ? '%' : '/', 0.7)
  }
  // One keeps to the ramp with a spyglass, the other wanders off past the well.
  for (const { out, home, post, speed } of [
    { out: 26, home: 46.4, post: foot - 7, speed: 5.5 },
    { out: 27.8, home: 42.6, post: Math.max(8, foot - 34), speed: 6.5 }
  ]) {
    const far = door - post
    const gone = clamp((t - out) / (far / speed))
    const back = clamp((t - home) / (far / speed))
    if (t < out || back >= 1) continue
    const at = mix(mix(door, post, gone), door, back)
    const looks = gone >= 1 && back <= 0
    // Look one way, then the other, and at last give up.
    const pose = !looks ? 'walk' : t > home - 2.4 ? 'shrug' : 'scan'
    const dir = back > 0 ? 1 : looks && Math.floor((t - out) / 2.6) % 2 ? 1 : -1
    const row = at > foot ? y - (at - foot) / 2 : ground(at)
    drawVisitor(cells, at, row, pose, t, { dir })
  }
}
