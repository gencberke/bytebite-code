// The melon thieves' visits: a kettle ship that lands with its crew and picker, and a small picker that
// strays in alone. Every step is a function of the visit's own seconds, so any moment can be drawn.
import type { CellCanvas, Sprite } from '../cell-canvas'
import { chance, clamp, during, ease, mix, wrap } from './curves'
import {
  BLADES,
  drawFolk,
  drawVisitor,
  MELON,
  PICKER,
  POD,
  POD_LEGS,
  POD_STEAM,
  PUFF,
  SHIP,
  SHIP_LEGS,
  SHIP_STEAM,
  SMALL_BLADES,
  SMALL_PICKER,
  SMALL_WHEEL,
  WHEEL
} from './figures'
import type { Ground } from './worm'

type PickerState = {
  /** Which way it faces, how far it has rolled, and whether the front wheel turns the sand over. */
  dir: 1 | -1
  rolled: number
  digging: boolean
  small?: boolean
  /** How full the net is, from 0 to 1. */
  load: number
}

function drawPicker(cells: CellCanvas, x: number, ground: Ground, time: number, state: PickerState) {
  const { dir, rolled, digging, small = false, load } = state
  const y = ground(x)
  const shake = digging && Math.floor(time * 6) % 2 ? 1 : 0
  const turned = (rate: number, frames: readonly Sprite[]) => frames[wrap(Math.floor(rate), frames.length)]!
  // The net behind fills as it goes.
  const net = small ? ['(%%)', '(%%%)'] : ['(%%%)', '(%%%%%)', '(%%%%%)']
  const filled = net.slice(0, 1 + Math.floor(load * (net.length - 0.01)))
  cells.stamp([...filled].reverse(), x - dir * (small ? 8 : 14), y, { flip: dir < 0, clear: true })
  cells.stamp(small ? SMALL_PICKER : PICKER, x, y - (small ? 1 : 2) - (small ? 0 : shake), {
    flip: dir < 0,
    clear: true
  })
  for (const at of small ? [-3, 3] : [-6, 5])
    cells.stamp(turned(rolled * dir * 0.6, small ? SMALL_WHEEL : WHEEL), x + at * dir, y, { clear: true })
  // Steam from the stove pipe.
  for (let i = 0; i < 4; i++) {
    const age = wrap(time * 0.9 + i * 0.8, 3.2)
    cells.stamp(
      [age < 0.8 ? 'o' : age < 1.8 ? '( )' : '.  .'],
      x + dir * ((small ? 1 : 1.5) - age * 2.4),
      y - (small ? 5 : 9) - age * 1.5,
      {
        ink: 0.8 - age * 0.2
      }
    )
  }
  const digX = x + (small ? 9 : 15) * dir
  cells.stamp(turned(time * (digging ? 7 : 1), small ? SMALL_BLADES : BLADES), digX, ground(digX) + (digging ? 1 : 0), {
    clear: true
  })
  if (!digging) return
  for (let i = 0; i < (small ? 7 : 14); i++) {
    // Sand flies up in front of the wheel, and now and then a melon with it.
    const age = wrap(time * 1.1 + chance(i, 7), 1)
    const far = (3 + 9 * chance(i, 8)) * age
    const up = (small ? 5 : 9) * (0.6 + 0.4 * chance(i, 9)) * age * (1 - age) * 2.4
    if (i === 0 && Math.floor(time * 1.1 + chance(i, 7)) % 2) cells.stamp(MELON, digX - dir * far * 1.4, y - up - 2)
    else cells.put(digX + dir * far, ground(digX) - up, age < 0.4 ? '*' : age < 0.7 ? ':' : '.', 0.9 - age * 0.4)
  }
}

/** The furrow a picker leaves, filling in behind it. */
function drawFurrow(cells: CellCanvas, from: number, to: number, ground: Ground, ink: number) {
  if (ink <= 0) return
  const [low, high] = from < to ? [from, to] : [to, from]
  for (let x = Math.round(low); x <= high; x++)
    cells.put(x, ground(x) + (x % 3 === 0 ? 1 : 0), "v_.,-'".charAt(Math.floor(chance(x, 11) * 6)), ink * 0.75)
}

/** How long a visit by ship lasts, the last wave goodbye included. */
export const VISIT_SECONDS = 58

/** The kettle comes down at `x`; its picker digs toward the left until the folk have had enough. */
export function drawVisit(cells: CellCanvas, t: number, x: number, ground: Ground, { small = false, seed = 0 } = {}) {
  if (t < 0 || t > VISIT_SECONDS) return
  const y = ground(x)
  const lift = (1 - ease(t / 7)) * (y + 12) + ease((t - 43) / 8) * (y + 14)
  const sway = lift > 0.5 ? Math.sin(t * 2.2) * 1.5 + ease((t - 43) / 8) * 26 * (seed % 2 ? -1 : 1) : 0
  const half = small ? 7 : 17
  const near = clamp(1 - lift / 34)
  // Its shadow gathers before it lands, and the sand jumps.
  if (lift > 0.5 && near > 0) {
    for (let c = -half * near; c <= half * near; c++)
      if (chance(Math.round(c), 1) > 0.35) cells.put(x + c, y, ':', 0.55 * near)
    for (let i = 0; i < 18; i++) {
      const away = (chance(i, 12) - 0.5) * (small ? 44 : 110)
      if (chance(i, Math.floor(t * 7)) > 0.6) cells.put(x + away, ground(x + away) - 1, '.', 0.7 * near)
    }
  }
  for (const at of [6.2, 43.2])
    for (let i = 0; i < 6; i++) {
      const age = t - at - i * 0.12
      if (age <= 0 || age >= 2.2) continue
      const away = (i % 2 ? 1 : -1) * (half + i + age * 6)
      cells.stamp(PUFF[Math.min(3, Math.floor(age * 1.7))]!, x + away, y - age * 0.7, { ink: 0.7 - age * 0.25 })
    }

  if (!small) {
    // The picker rolls out from behind the ship, digs, loses its nerve and backs away.
    const out = ease((t - 10) / 3) * 34 + clamp((t - 13) / 13) * 26
    const back = ease((t - 34) / 6)
    const rolled = out * (1 - back)
    const digging = t > 13 && t < 31
    const at = x - 4 - rolled
    drawFurrow(cells, x - 52, x - 22 - rolled - 8, ground, t > 13 && back < 1 ? 0.8 : 0.8 * (1 - ease((t - 40) / 14)))
    if (t > 9 && t < 41)
      drawPicker(cells, at + (t > 31 && t < 34 ? Math.sin(t * 22) : 0), ground, t, {
        dir: -1,
        rolled,
        digging,
        load: clamp((t - 14) / 15)
      })
    // Two of the herders rise out of the sand in front of it.
    for (const i of [0, 1]) {
      const post = x - 92 - i * 13
      const come = clamp((t - 14 - i * 0.8) / 11)
      if (t <= 14 + i * 0.8) continue
      const leave = clamp((t - 48 - i) / 9)
      const place = mix(post - 34, post, come) - leave * 34
      const pose =
        leave > 0 ? 'walk' : come < 0.6 ? 'crawl' : come < 1 ? 'sneak' : t < 33 ? 'swing' : t < 47 ? 'cheer' : 'stand'
      if (leave < 1) drawFolk(cells, place, ground(place), pose, t + i * 0.4, { dir: leave > 0 ? -1 : 1, who: i + 1 })
    }
  }

  const posts = small ? [13] : [25, 48]
  for (const [i, dx] of posts.entries()) {
    const out = 8.5 + i * 0.7
    const back = 35 + i * 0.4
    const post = x + dx
    const door = x + (small ? 2 : 5)
    const fighting = t > 21 && t < 32
    const step = fighting ? Math.sin(t * 1.9 + i) * 1.2 : 0
    if (t > out && t < back + 3.4) {
      const go = clamp((t - out) / ((post - door) / 5))
      const flee = clamp((t - back) / 3)
      const at = mix(mix(door, post, go), door, flee)
      const pose = t > 32.5 && t < back ? 'dizzy' : flee > 0 ? 'run' : go < 1 ? 'walk' : fighting ? 'swing' : 'stand'
      drawVisitor(cells, at + (flee > 0 ? 0 : step), ground(at), pose, t + i * 0.3, { dir: flee > 0 ? -1 : 1 })
    }
    // One of the herders comes to each on their belly, rises, and stays to wave them off.
    const start = 9.5 + i * 0.7
    if (t <= start) continue
    const meet = post + 11
    const come = clamp((t - start) / 10)
    const leave = clamp((t - 51 - i * 0.3) / 6)
    if (leave >= 1) continue
    const at = mix(meet + 30, meet, come) + leave * 30
    const pose =
      leave > 0 ? 'walk' : come < 0.55 ? 'crawl' : come < 1 ? 'sneak' : fighting ? 'swing' : t > 41 ? 'cheer' : 'stand'
    drawFolk(cells, at + step, ground(at), pose, t + i * 0.45, { dir: leave > 0 ? 1 : -1, who: i + seed })
    const beat = wrap(t * 1.25 + i * 0.4, 1)
    if (fighting && beat < 0.35)
      cells.stamp(beat < 0.18 ? [' ` ', '-*-', " ' "] : ['. .', ' + ', "' '"], post + 5.5, ground(post) - 2)
  }

  if (lift >= y + 12) return
  const legs = small ? POD_LEGS : SHIP_LEGS
  const hull = y - lift - legs.length
  const down = lift < 1.5
  const shipX = x + sway
  if (down) cells.stamp(legs, x, y - lift, { clear: true })
  else cells.stamp((small ? POD_STEAM : SHIP_STEAM)[Math.floor(t * 7) % 3]!, shipX, y - lift, { ink: 0.85 })
  cells.stamp(small ? POD : SHIP, shipX, hull, { clear: true })
  if (small) {
    for (let i = 0; i < 2; i++) {
      const age = wrap(t * 0.9 + i, 2)
      cells.put(shipX - 4 - age * 2, hull - 5 - age * 1.4, age < 1 ? 'o' : '.', 0.7 - age * 0.25)
    }
    return
  }
  for (let i = 0; i < 4; i++) {
    const age = wrap(t * 0.9 + i * 0.8, 3.2)
    cells.stamp([age < 0.8 ? 'o' : age < 1.8 ? '( )' : '.  .'], shipX - 7 - age * 2.2, hull - 10 - age * 1.6, {
      ink: 0.8 - age * 0.2
    })
  }
  cells.stamp([['(', '|', ')', '|'][Math.floor(t * 3) % 4]!], shipX + 5.5, hull - 9)
  cells.stamp(['*'], shipX - 15 + (Math.floor(t * 4) % 5) * 7.4, hull - 4)
}

export const STRAY_SECONDS = 34

/**
 * A small picker rolls in from an edge, digs, meets someone who will not have it, and rolls out again.
 * That someone lives there: between visits they sit and look at the sand.
 */
export function drawStray(
  cells: CellCanvas,
  t: number,
  edge: number,
  dir: 1 | -1,
  ground: Ground,
  { hides = false } = {}
) {
  if (t >= 0 && t <= STRAY_SECONDS) {
    const go = ease(t / 6) * 24 + clamp((t - 6) / 11) * 9
    const rolled = go * (1 - ease((t - 21) / 7))
    const x = edge + dir * (rolled - 14)
    drawFurrow(cells, edge + dir * 10, edge + dir * (go - 4), ground, 0.8 * during(t, 6, STRAY_SECONDS, 5))
    drawPicker(cells, x + (t > 18 && t < 21 ? Math.sin(t * 22) : 0), ground, t, {
      dir,
      rolled,
      digging: t > 6 && t < 18,
      small: true,
      load: clamp((t - 7) / 10)
    })
  }
  const pose =
    t < 9 || t > STRAY_SECONDS
      ? 'sit'
      : t < 14
        ? 'sneak'
        : t < 22
          ? 'swing'
          : t < 29
            ? 'cheer'
            : t < 33
              ? 'walk'
              : 'stand'
  const x = edge + dir * (43 - 4 * during(t, 9, 33, 4))
  // Too slow to run: flat on the sand, peering over the crest.
  if (hides) return drawFolk(cells, x, ground(x), 'crawl', Math.floor(t / 3) * 0.3, { dir: -dir, who: 1 })
  drawFolk(cells, x, ground(x), pose, t, { dir: t > 29 && t < 33 ? dir : -dir, who: 1 })
}
