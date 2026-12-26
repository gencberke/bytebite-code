// Worm Road: a wide desert seen from the side, dune behind dune, where wrapped herders ride striped
// worms that carry gardens, lanterns and melons (D-98). Each lane of sand is a stage with its own depth. One
// round lasts about eight minutes: mostly wind, walking and worms, with a few larger moments far apart. Both
// edges have their own, because they are all a conversation shows.
import type { CellCanvas, Sprite } from '../cell-canvas'
import { CellCanvas as Canvas } from '../cell-canvas'
import type { PaintedScene } from '../painted-scene'
import { chance, clamp, during, ease, mix, wrap } from './curves'
import {
  BIRD,
  drawFolk,
  FIRE,
  GOAT,
  HOPPER,
  KITE,
  LANTERN,
  MELON,
  MELONS,
  PALM,
  POT,
  RIDER_WITH_PENNANT,
  SHRUB,
  SLEEPER,
  SPROUT,
  TENT,
  WELL,
  type Look,
  type Pose
} from './figures'
import { drawTrembling, frightOf, GREAT_SECONDS, greatShip, tremblingAt } from './great-ship'
import { drawHaze, drawPlume, drawStars, groundOf, layArch, layButte, layMoon, laySand, type Dune } from './land'
import { drawStray, drawVisit } from './visit'
import { drawWorm, route, type Ground, type Stretch, type WormLook } from './worm'

/** Seconds in one round of everything that happens. */
const ROUND = 470

/** When the larger moments start, in seconds of the round, with quiet stretches between them. */
const STRAY_RIGHT = 30
const SHOW = 90
const STRAY_LEFT = 138
const VISIT = 200
const VISIT_LEFT = 290
const GREAT = 366

/**
 * The lanes from the horizon to the nearest, as shares of the height. The first four stay above New
 * session's greeting, even in a short window.
 */
const LANES = [0.135, 0.195, 0.27, 0.36, 0.52, 0.665, 0.805, 0.945]
const [HORIZON, FAR, RIDGE, STAGE, UPPER, MIDDLE, LOWER, NEAR] = [0, 1, 2, 3, 4, 5, 6, 7] as const

/** The dunes of each lane. Those near an edge keep their distance from it at any width. */
function dunesOf(cols: number): Dune[][] {
  const right = (x: number) => cols - x
  // A wide window gets more dunes, not flatter ones.
  const between = (from: number, to: number, height: number, seed: number): Dune[] => {
    const count = to > from ? Math.max(1, Math.round((to - from) / 120)) : 0
    return Array.from({ length: count }, (_, i) => ({
      x: from + ((i + 0.35 + 0.4 * chance(i, seed)) * (to - from)) / count,
      left: 72 + 34 * chance(i, seed + 1),
      right: 26 + 14 * chance(i, seed + 2),
      height: height * (0.65 + 0.6 * chance(i, seed + 3))
    }))
  }
  return [
    [...between(-20, cols + 20, 3, 1)],
    [
      { x: 30, left: 66, right: 24, height: 6 },
      ...between(70, right(60), 6, 11),
      { x: right(18), left: 60, right: 24, height: 6 }
    ],
    [
      { x: cols * 0.34, left: 124, right: 50, height: 16 },
      { x: 24, left: 60, right: 24, height: 4 },
      ...between(cols * 0.52, right(30), 5, 21)
    ],
    [
      { x: 40, left: 60, right: 30, height: 3 },
      { x: right(24), left: 90, right: 40, height: 2.5 }
    ],
    [
      { x: 34, left: 58, right: 22, height: 7 },
      ...between(90, right(90), 5, 31),
      { x: right(14), left: 58, right: 24, height: 6 }
    ],
    [
      { x: 10, left: 50, right: 28, height: 6 },
      ...between(90, right(90), 5, 41),
      { x: right(36), left: 60, right: 22, height: 8 }
    ],
    [
      { x: 42, left: 60, right: 24, height: 7 },
      ...between(100, right(100), 5, 51),
      { x: right(10), left: 54, right: 24, height: 5 }
    ],
    [
      { x: 6, left: 50, right: 34, height: 5 },
      ...between(60, right(80), 6, 61),
      { x: right(30), left: 74, right: 28, height: 8 }
    ]
  ]
}

type Lane = { ground: Ground; dunes: Dune[]; ink: number }

function layLand(cols: number, rows: number) {
  const land = new Canvas(cols, rows)
  const dunes = dunesOf(cols)
  const lanes: Lane[] = LANES.map((share, i) => ({
    dunes: dunes[i]!,
    ground: groundOf(
      cols,
      share * rows + dunes[i]!.reduce((most, { height }) => Math.max(most, height), 0) * 0.3,
      dunes[i]!,
      i * 7
    ),
    // Distance pales it.
    ink: mix(0.42, 1, ease(i / 3.4))
  }))
  const grown = clamp(rows / 107, 0.75, 1.5)
  const high = (height: number) => Math.round(height * grown)
  layMoon(land, cols * 0.77, rows * 0.1, high(8))
  for (const [i, { ground, ink }] of lanes.entries()) {
    land.depth = i
    const behind = (x: number) => ground(x) + 2
    if (i === HORIZON) {
      layButte(land, cols * 0.42, behind, 40, high(9), { ink: 0.5, seed: 3 })
      layButte(land, cols * 0.48, behind, 17, high(12), { ink: 0.5, seed: 5 })
      layButte(land, cols * 0.13, behind, 30, high(6), { ink: 0.45, seed: 8 })
      layButte(land, cols * 0.95, behind, 36, high(8), { ink: 0.45, seed: 9 })
    }
    if (i === FAR) layButte(land, cols * 0.61, behind, 24, high(11), { ink: 0.6, seed: 12 })
    if (i === STAGE) {
      layButte(land, 3, behind, 34, high(21), { seed: 17 })
      layArch(land, cols - 27, behind, 56, high(19), { seed: 23 })
    }
    if (i === MIDDLE) layButte(land, cols - 3, behind, 24, high(13), { seed: 29 })
    if (i === NEAR) layButte(land, cols * 0.7, behind, 36, high(8), { seed: 31 })
    const below = Math.ceil(((LANES[i + 1] ?? 1.1) - LANES[i]!) * rows + 10)
    laySand(land, ground, dunes[i]!, { ink, seed: i * 5 + 1, reach: i < 2 ? 6 : 9, below })
  }
  return { land, lanes }
}

type Ride = WormLook & { lane: number; at: number; way: ReturnType<typeof route> }

/** Every worm of the round: when it sets out, in which lane, and its way through the sand. */
function ridesOf(cols: number, lanes: Lane[]): Ride[] {
  const across = cols / 2
  const ground = (lane: number) => lanes[lane]!.ground
  const large = { length: 20, girth: 1.65 }
  const small = { length: 15, girth: 1.35, seat: 0.4 }
  const flag = { rider: RIDER_WITH_PENNANT }
  // The worms are the road's carts as well: what they carry goes under the sand with them.
  const lanterns = { load: [{ sprite: LANTERN, seat: 0.66 }] }
  const goods = {
    load: [
      { sprite: MELONS, seat: 0.6 },
      { sprite: POT, seat: 0.78 }
    ]
  }
  const leaps = (count: number, leap: number, high: number, gap: number): Stretch[] => [
    { under: 10 },
    ...Array.from({ length: count }, () => [{ leap, high }, { under: gap }]).flat()
  ]
  const enough = (leap: number, gap: number) => Math.ceil((across + 30) / (2 * leap + gap))
  const crossing = (lane: number, dir: 1 | -1, leap = 8.5, high = 7, gap = 14) =>
    route(dir > 0 ? -14 : across + 14, dir, ground(lane), leaps(enough(leap, gap), leap, high, gap))
  // In or out at one edge, so the strips beside a conversation have riders of their own.
  const atEdge = (lane: number, side: 'left' | 'right', inward: boolean, stretches: Stretch[]) => {
    const dir = (side === 'left') === inward ? 1 : -1
    const start = inward ? (side === 'left' ? -7 : across + 7) : side === 'left' ? 36 : across - 36
    return route(start, dir, ground(lane), stretches)
  }
  const jump: Stretch[] = [{ under: 11 }, { leap: 7, high: 6 }, { under: 26 }]
  const twice: Stretch[] = [{ under: 9 }, { leap: 6, high: 5 }, { under: 5 }, { leap: 6, high: 5 }, { under: 24 }]
  const plough: Stretch[] = [{ under: 6 }, { ride: 30 }, { under: 24 }]
  // Three together at one edge, the middle one the other way.
  const abreast = (lane: number, side: 'left' | 'right', at: number): Ride[] =>
    [0, 1, 2].map((i) => ({ lane: lane + i, at: at + i * 0.8, way: atEdge(lane + i, side, i !== 1, jump), ...small }))
  const throughArch: Stretch[] = [{ under: 14.5 }, { leap: 6, high: 6.4 }, { under: 26 }]

  const old: Omit<Ride, 'at' | 'way'> = {
    lane: FAR,
    length: 74,
    girth: 4.6,
    ink: 0.5,
    tone: 0.5,
    rider: null,
    load: [
      { sprite: SHRUB, seat: 0.2 },
      { sprite: PALM[0]!, seat: 0.31 },
      { sprite: SHRUB, seat: 0.42 },
      { sprite: PALM[1]!, seat: 0.52 }
    ],
    speed: 3.2
  }
  const slowly = (x0: number, dir: 1 | -1) =>
    route(x0, dir, (x) => ground(FAR)(x) + 1, [{ under: 16 }, { leap: 32, high: 9 }, { under: 100 }], -14)

  return [
    // The old one: far off and slow, as long as a dune, with a garden that has grown on its back.
    { ...old, at: 2, way: slowly(across * 0.12, 1) },
    { ...old, at: 262, way: slowly(across * 0.86, -1) },

    // Travellers along the road, one at a time.
    { lane: NEAR, at: 24, way: crossing(NEAR, -1, 10, 8, 20), length: 23, girth: 1.8 },
    {
      lane: STAGE,
      at: 46,
      way: route(14, 1, ground(STAGE), [{ under: 8 }, { ride: across * 0.42 }, { leap: 8, high: 6 }, { under: 30 }]),
      ...large,
      ...flag,
      ...goods
    },
    {
      lane: NEAR,
      at: 128,
      way: route(-14, 1, ground(NEAR), [{ ride: across + 40 }]),
      length: 26,
      girth: 1.75,
      ...flag,
      ...goods
    },
    { lane: RIDGE, at: 146, way: crossing(RIDGE, -1, 10, 8.5, 22), length: 23, girth: 1.8 },
    {
      lane: STAGE,
      at: 164,
      way: route(across - 34, -1, ground(STAGE), [{ under: 8 }, { ride: across * 0.45 }, { under: 30 }]),
      ...large,
      ...goods
    },
    { lane: NEAR, at: 262, way: crossing(NEAR, 1, 10, 8, 24), length: 23, girth: 1.8, ...flag },
    { lane: RIDGE, at: 296, way: crossing(RIDGE, 1, 9, 7.5, 26), length: 20, girth: 1.7, ...lanterns },

    // The show: three abreast, one behind the other in depth, then three back the other way, so the
    // two rows pass through each other in the middle.
    ...([1, -1] as const).flatMap((dir, wave) =>
      [FAR, RIDGE, STAGE].map((lane, i) => ({
        lane,
        at: SHOW + wave * 5 + i * 0.7,
        way: crossing(lane, dir, 8, 5.5 + i * 0.7, 17),
        length: 15 + i * 2.5,
        girth: 1.25 + i * 0.2,
        ...(i === 1 ? flag : {})
      }))
    ),

    // The left edge.
    { lane: UPPER, at: 5, way: atEdge(UPPER, 'left', true, jump), ...small },
    { lane: MIDDLE, at: 5.9, way: atEdge(MIDDLE, 'left', true, jump), ...small, ...flag },
    { lane: LOWER, at: 36, way: atEdge(LOWER, 'left', false, plough), ...small, ...lanterns },
    { lane: STAGE, at: 70, way: atEdge(STAGE, 'left', false, twice), ...small },
    { lane: LOWER, at: 84, way: atEdge(LOWER, 'left', true, twice), ...small, ...flag },
    { lane: MIDDLE, at: 118, way: atEdge(MIDDLE, 'left', true, plough), ...small, ...lanterns },
    ...abreast(UPPER, 'left', 180),
    { lane: UPPER, at: 214, way: atEdge(UPPER, 'left', false, plough), ...small, ...flag },
    { lane: LOWER, at: 238, way: atEdge(LOWER, 'left', true, jump), ...small },
    { lane: MIDDLE, at: 264, way: atEdge(MIDDLE, 'left', false, twice), ...small, ...flag },
    { lane: LOWER, at: 322, way: atEdge(LOWER, 'left', false, plough), ...small, ...lanterns },

    // The right edge. Some of them jump through the arch.
    { lane: STAGE, at: 14, way: atEdge(STAGE, 'right', false, throughArch), ...small },
    { lane: UPPER, at: 56, way: atEdge(UPPER, 'right', true, plough), ...small, ...flag, ...lanterns },
    { lane: LOWER, at: 78, way: atEdge(LOWER, 'right', true, jump), ...small },
    { lane: NEAR, at: 78.9, way: atEdge(NEAR, 'right', true, jump), ...small },
    { lane: LOWER, at: 112, way: atEdge(LOWER, 'right', false, twice), ...small },
    { lane: STAGE, at: 140, way: atEdge(STAGE, 'right', false, throughArch), ...small, ...flag },
    { lane: UPPER, at: 172, way: atEdge(UPPER, 'right', true, plough), ...small, ...lanterns },
    ...abreast(UPPER, 'right', 206),
    { lane: LOWER, at: 250, way: atEdge(LOWER, 'right', false, plough), ...small, ...lanterns },
    { lane: STAGE, at: 278, way: atEdge(STAGE, 'right', false, throughArch), ...small },
    { lane: UPPER, at: 306, way: atEdge(UPPER, 'right', true, twice), ...small },
    { lane: LOWER, at: 336, way: atEdge(LOWER, 'right', true, jump), ...small, ...flag },

    // Under the great shadow the worms bolt as well.
    { lane: RIDGE, at: GREAT + 3, way: crossing(RIDGE, -1, 9, 6, 8), ...small, speed: 15 },
    { lane: UPPER, at: GREAT + 2.5, way: atEdge(UPPER, 'right', false, twice), ...small, speed: 11 },
    { lane: MIDDLE, at: GREAT + 5, way: atEdge(MIDDLE, 'left', false, twice), ...small, ...flag, speed: 11 },
    { lane: LOWER, at: GREAT + 5.6, way: atEdge(LOWER, 'left', false, twice), ...small, speed: 11 }
  ]
}

function layOut(cols: number, rows: number) {
  const { land, lanes } = layLand(cols, rows)
  const rides = ridesOf(cols, lanes)
  const peaks = lanes.flatMap(({ dunes, ground, ink }, lane) =>
    dunes.filter(({ height }) => height > 5).map(({ x }) => ({ lane, x, y: ground(x), ink }))
  )
  const right = cols
  const horizon = Math.ceil(Math.max(...Array.from({ length: cols }, (_, x) => lanes[HORIZON]!.ground(x)))) + 1
  const great = greatShip(cols, rows, { nose: 30, ground: lanes[STAGE]!.ground, horizon })

  return (cells: CellCanvas, time: number) => {
    const clock = wrap(time, ROUND)
    const since = (at: number) => wrap(time - at, ROUND)
    // Now and then the wind gets up, all along the road.
    const alarm = since(GREAT)
    const wind =
      0.18 +
      0.82 *
        Math.max(
          during(clock, 66, 88, 6),
          during(clock, 180, 200, 6),
          0.5 * during(clock, 266, 284, 5),
          tremblingAt(alarm)
        )
    cells.startFrom(land)
    great.drawShadow(cells, alarm)
    // Everyone is drawn in the same order in every frame, so a count tells them apart.
    let someone = 0
    const fright = (x: number) => frightOf(alarm, x, someone++, cols)
    cells.depth = HORIZON
    drawStars(cells, rows * 0.12, time)
    for (let i = 0; i < 5; i++) {
      const x = wrap(time * 4 + i * 8, cols * 2.4) - 10
      const y = rows * 0.05 + 2 * Math.sin(time * 0.6 + i * 2) + Math.abs(i - 2) * 1.3
      cells.stamp(BIRD[Math.floor(time * 3.5 + i) % 3]!, x, y, { ink: 0.6 })
    }

    for (const [lane, { ground, ink: depthInk }] of lanes.entries()) {
      cells.depth = lane
      const ink = Math.min(1, depthInk + 0.12)
      const folk = (x: number, pose: Pose, look: Look = {}, clockOf = time + x) => {
        const { x: at, mood, dir } = fright(x)
        if (mood === 'calm') drawFolk(cells, x, ground(x), pose, clockOf, { ink, ...look })
        if (mood === 'flees') drawFolk(cells, at, ground(at), 'flee', clockOf, { ink, who: look.who, dir })
        if (mood === 'returns')
          drawFolk(cells, at, ground(at), look.carry ? 'carry' : 'walk', clockOf, { ink, ...look, dir })
      }
      const goat = (x: number, step: number, flip = false, load?: Sprite) => {
        const { x: at, mood, dir } = fright(x)
        if (mood === 'gone') return
        const calm = mood === 'calm'
        const legs = calm ? step : Math.floor(time * (mood === 'flees' ? 8 : 4)) % 2
        cells.stamp(GOAT[legs]!, at, ground(at), { ink, clear: true, flip: calm ? flip : dir < 0 })
        if (load && mood !== 'flees') cells.stamp(load, at - 1, ground(at) - 3, { ink })
      }
      const grazing = (x: number, i: number) => {
        const phase = time * 0.2 + i * 2
        goat(x + 4 * Math.sin(phase), Math.cos(phase) > 0.4 ? Math.floor(time * 3) % 2 : 0, i % 2 === 1)
      }
      // Where someone is who crosses the whole road at `speed` columns a second.
      const passing = (speed: number, offset: number, span = cols + 60) => {
        const x = wrap(time * Math.abs(speed) + offset, span) - 30
        return speed > 0 ? x : cols - x
      }
      const passer = (speed: number, offset: number, look: Look = {}, pose: Pose = 'walk') =>
        folk(passing(speed, offset), pose, { dir: Math.sign(speed), ...look }, time + offset)
      // Out with empty hands and back with something on the head, resting at both ends.
      const errand = (from: number, to: number, seconds: number, look: Look, load = POT) => {
        const turn = wrap(time / seconds + from * 0.013, 2)
        const back = turn >= 1
        const go = clamp((back ? turn - 1 : turn) * 1.35)
        const x = back ? mix(to, from, go) : mix(from, to, go)
        const pose = go >= 1 ? 'stand' : back ? 'carry' : 'walk'
        folk(x, pose, { ...look, dir: back === to > from ? -1 : 1, carry: back && go < 1 ? load : undefined })
      }
      // Bent low, then flat to look about, then on again.
      const patrol = (speed: number, offset: number) => {
        for (let i = 0; i < 3; i++) {
          const beat = wrap(time + offset, 9)
          const steps = Math.floor((time + offset) / 9) * 6 + Math.min(beat, 6)
          const x = wrap(steps * Math.abs(speed) + offset * 7 - i * 15, cols + 70) - 35
          const moves = beat < 6
          folk(
            speed > 0 ? x : cols - x,
            moves ? 'sneak' : 'crawl',
            { dir: Math.sign(speed), who: i },
            moves ? time + i * 0.3 : i * 0.3
          )
        }
      }
      const watching = clock > SHOW && clock < SHOW + 34

      if (lane === FAR) {
        for (let i = 0; i < 7; i++) {
          // A caravan so far off that it is only marks on the crest.
          const { x, mood } = fright(passing(1.5, i * 5 + 40))
          if (mood !== 'gone') cells.stamp(i % 3 === 2 ? ['.m,'] : ['^', '!'], x, ground(x), { ink: 0.7 })
        }
      }
      if (lane === RIDGE) {
        // The caravan climbs the great dune against the sky.
        passer(2.6, 62, { who: 0, gear: 'lantern' })
        for (const offset of [48, 37, 26]) {
          const x = passing(2.6, offset)
          goat(x, Math.floor(time * 4 + offset) % 2, false, POT)
        }
        passer(2.6, 13, { who: 1, carry: POT }, 'carry')
        passer(2.6, 0, { who: 2, gear: 'crook' })
        const x = 40
        folk(x, watching ? 'cheer' : 'wave', { who: 2 }, time * 0.6)
        // Let go of, the kite sails off; there is another one when its owner is back.
        const loose = alarm > 5.5 && alarm < GREAT_SECONDS ? alarm - 5.5 : 0
        const kiteX = x + 13 + (3 + 5 * wind) * Math.sin(time * 0.8) + loose * 5
        const kiteY = ground(x) - 9 + 1.3 * Math.sin(time * 1.3) - loose * 1.6
        for (let i = 1; i < 9 && !loose; i++)
          cells.put(
            mix(x + 3, kiteX, i / 9),
            mix(ground(x) - 3, kiteY, i / 9) + Math.sin(i * 0.35) * 1.4,
            '.',
            ink * 0.6
          )
        cells.stamp(KITE, kiteX, kiteY + 1, { ink })
      }
      if (lane === STAGE) {
        cells.stamp(WELL, 40, ground(40), { ink, clear: true })
        errand(46, 68, 9, { who: 2 })
        folk(right - 58, watching ? 'cheer' : 'stand', { who: 1, gear: 'crook', dir: -1 })
      }
      if (lane === UPPER) {
        cells.stamp(PALM[Math.floor(time * 0.9) % 2]!, right - 9, ground(right - 9), { ink, clear: true })
        // The melon garden on the right, and who looks after it.
        for (let i = 0; i < 5; i++)
          cells.stamp(chance(i, 71) > 0.3 ? MELON : SPROUT, right - 24 - i * 6, ground(right - 24 - i * 6) + (i % 2), {
            ink
          })
        folk(right - 40 + 3 * Math.sin(time * 0.1), watching ? 'wave' : 'sweep', { who: 0 })
        // And the one on the left that the visitors have an eye on.
        for (let i = 0; i < 3; i++)
          cells.stamp(i % 3 ? MELON : SPROUT, 40 + i * 6, ground(40 + i * 6) + (i % 2), { ink })
        folk(57, watching ? 'cheer' : 'sweep', { who: 0, dir: -1 })
      }
      if (lane === MIDDLE) {
        // The camp on the left: a fire, someone who plays and someone who listens.
        const x = 20
        cells.stamp(FIRE[Math.floor(time * 5) % 3]!, x, ground(x), { ink })
        for (let i = 0; i < 6; i++) {
          const age = wrap(time * 0.8 + i * 0.9, 5.4)
          const drift = Math.sin(age * 1.7 + i) * 1.4 + age * age * 0.7 * wind
          cells.put(
            x + drift,
            ground(x) - 3 - age * 1.8,
            age < 1.5 ? 'o' : age < 3 ? '.' : "'",
            ink * (0.75 - age * 0.12)
          )
        }
        folk(x - 11, 'play', { who: 1 })
        folk(x + 11, 'sit', { who: 0, dir: -1 })
        cells.stamp(SHRUB, right - 42, ground(right - 42) + 0.6, { ink })
      }
      if (lane === LOWER) {
        folk(12, watching ? 'wave' : 'stand', { who: 2, gear: 'crook' })
        errand(right - 14, right - 40, 10, { who: 1 }, MELONS)
        cells.stamp(TENT, right - 12, ground(right - 12), { ink, clear: true })
        patrol(4, 6)
      }
      if (lane === NEAR) {
        cells.stamp(TENT, 13, ground(13), { ink, clear: true })
        cells.stamp(SHRUB, cols * 0.3, ground(cols * 0.3) + 0.6, { ink })
        cells.stamp(PALM[Math.floor(time * 0.9 + 1) % 2]!, right - 10, ground(right - 10), { ink, clear: true })
        const { x, mood } = fright(passing(4.5, 40))
        const hop = Math.abs(Math.sin(time * 5)) * 1.6
        if (mood !== 'gone') cells.stamp(HOPPER[hop > 0.6 ? 1 : 0]!, x, ground(x) - hop, { ink })
        passer(4.5, 27, { who: 1 })
        passer(2.6, 150, { who: 0, carry: MELONS }, 'carry')
        passer(-2.8, 90, { who: 2, gear: 'lantern' })
        passer(-2.8, 76, { who: 1, gear: 'basket' })
        grazing(34, 0)
        grazing(47, 1)
        grazing(right - 32, 2)
        // Sleeps through everything, the great ship included.
        cells.stamp(SLEEPER[Math.floor(time * 0.7) % 2]!, right - 47, ground(right - 47), { ink, clear: true })
      }

      if (lane === STAGE) drawVisit(cells, since(VISIT), cols * 0.6, ground)
      if (lane === UPPER) drawVisit(cells, since(VISIT_LEFT), 11, ground, { small: true, seed: 1 })
      const hides = alarm > 4 && alarm < 63
      if (lane === LOWER) drawStray(cells, since(STRAY_LEFT), 0, 1, ground, { hides })
      if (lane === MIDDLE) drawStray(cells, since(STRAY_RIGHT), right, -1, ground, { hides })
      if (lane === STAGE) great.draw(cells, alarm)
      if (lane >= STAGE) drawTrembling(cells, alarm, ground, lane)
      for (const [i, ride] of rides.entries())
        if (ride.lane === lane)
          drawWorm(cells, ride.way, since(ride.at) * (ride.speed ?? 6), time, { ink, seed: i * 3, ...ride })
      for (const peak of peaks) if (peak.lane === lane) drawPlume(cells, peak.x, peak.y, time, wind, ink)
      if (lane >= FAR && lane < NEAR) drawHaze(cells, ground, 3 + lane * 0.6, time, wind, lane * 13)
    }
  }
}

export const wormRoad: PaintedScene = {
  characters: 5,
  ink: 1.5,
  // The old one at the horizon, the show, a quiet stretch with one rider, the picker at work, and the
  // last calm seconds before the great shadow.
  moments: [18, 106, 156, 226, GREAT],
  layOut
}
