// The striped sand worm. It follows one route: under the sand, out in a leap, back in, or along the
// top. Every part of the body passes the same places as the head, so it really leaves the ground and
// goes back into it. Lengths are in pixels: two columns or one row.
import type { CellCanvas, Sprite } from '../cell-canvas'
import { PUFF, RIDER } from './figures'
import { chance, clamp, ease, mix } from './curves'

/** The row of the sand at a column. */
export type Ground = (x: number) => number

export type Stretch =
  /** Under the sand for a length. */
  | { under: number }
  /** Out and back in, half as wide as `leap` and `high` above the sand. */
  | { leap: number; high: number }
  /** Along the top for a length, ploughing through the sand. */
  | { ride: number }

type Place = { x: number; y: number; z: number; ground: number; alongX: number; alongY: number }
type Point = { x: number; ground: number; z: number; at: number }
export type Route = { points: Point[]; length: number; crossings: { x: number; y: number; at: number }[]; dir: 1 | -1 }

/** How far under the sand a worm of the usual size goes. */
const DEEP = -4.5
const SHADES = '.:-=+*'

export function route(x0: number, dir: 1 | -1, ground: Ground, stretches: Stretch[], deep = DEEP): Route {
  let total = 0
  const pieces = stretches.map((stretch) => {
    const from = total
    total += 'leap' in stretch ? 2 * stretch.leap : 'ride' in stretch ? stretch.ride : stretch.under
    return { stretch, from, to: total }
  })
  const height = (along: number) => {
    let z = deep
    for (const { stretch, from, to } of pieces) {
      if ('leap' in stretch) z = Math.max(z, stretch.high * (1 - ((along - (from + to) / 2) / stretch.leap) ** 2))
      if ('ride' in stretch) {
        // Low enough that the sand hides its belly.
        const surfaced = ease((along - from) / 6) * ease((to - along) / 6)
        z = Math.max(z, mix(deep, 0.55 + 0.6 * Math.sin(along * 0.5), surfaced))
      }
    }
    return z
  }
  const points: Point[] = []
  const crossings: Route['crossings'] = []
  let at = 0
  for (let along = 0; along <= total; along += 0.25) {
    const x = x0 + dir * along
    const point = { x, ground: ground(x * 2), z: height(along), at: 0 }
    const last = points.at(-1)
    if (last) {
      at += Math.hypot(point.x - last.x, point.ground - point.z - (last.ground - last.z))
      if (last.z < 0 !== point.z < 0) crossings.push({ x, y: point.ground, at })
    }
    point.at = at
    points.push(point)
  }
  return { points, length: at, crossings, dir }
}

function placeAt({ points, length }: Route, at: number): Place | undefined {
  if (at < 0 || at > length) return
  let low = 0
  let high = points.length - 1
  while (high - low > 1) {
    const middle = (low + high) >> 1
    if (points[middle]!.at <= at) low = middle
    else high = middle
  }
  const p = points[low]!
  const q = points[high]!
  const x = q.x - p.x
  const y = q.ground - q.z - (p.ground - p.z)
  const length_ = Math.hypot(x, y) || 1
  return { x: p.x, y: p.ground - p.z, z: p.z, ground: p.ground, alongX: x / length_, alongY: y / length_ }
}

export type WormLook = {
  length: number
  girth: number
  ink?: number
  tone?: number
  /** Frames of who sits on it; none for a wild one. */
  rider?: readonly Sprite[] | null
  /** Where they sit, in shares of the body from the head. */
  seat?: number
  seed?: number
  /** What grows or stands on its back, and where, in shares of the body from the head. */
  load?: { sprite: Sprite; seat: number }[]
  /** Pixels a second along its route, for how the thrown sand falls. */
  speed?: number
}

type Part = Place & { k: number }

/** For each cell the body may reach, how far inside it lies and which part it belongs to. */
let depths = new Float32Array(0)
let owners = new Uint16Array(0)

function drawBody(cells: CellCanvas, parts: Part[], radius: (k: number) => number, look: Required<WormLook>) {
  const out = parts.filter((part) => part.z > -2 * Math.max(1, look.girth / 2))
  if (!out.length) return
  let left = Infinity
  let right = -Infinity
  let top = Infinity
  let bottom = -Infinity
  for (const part of out) {
    left = Math.min(left, part.x)
    right = Math.max(right, part.x)
    top = Math.min(top, part.y)
    bottom = Math.max(bottom, part.ground)
  }
  const reach = look.girth * 1.3 + 1.2
  const x0 = Math.max(0, Math.floor((left - reach) * 2))
  const y0 = Math.max(0, Math.floor(top - reach))
  const wide = Math.min(cells.cols - 1, Math.ceil((right + reach) * 2)) - x0 + 1
  const tall = Math.min(cells.rows - 1, Math.ceil(bottom)) - y0 + 1
  if (wide <= 0 || tall <= 0) return
  if (depths.length < wide * tall) {
    depths = new Float32Array(wide * tall)
    owners = new Uint16Array(wide * tall)
  }
  depths.fill(-Infinity, 0, wide * tall)
  for (const [i, part] of out.entries()) {
    const size = radius(part.k)
    const far = size + 1.15
    const last = Math.min(tall - 1, Math.ceil(part.y + far) - y0)
    for (let row = Math.max(0, Math.floor(part.y - far) - y0); row <= last; row++) {
      if (row + y0 > part.ground - 0.5) break
      const dy = row + y0 + 0.5 - part.y
      const end = Math.min(wide - 1, Math.ceil((part.x + far) * 2) - x0)
      for (let col = Math.max(0, Math.floor((part.x - far) * 2) - x0); col <= end; col++) {
        // Every cell under every part, every frame: `Math.hypot` is many times slower here.
        const dx = (col + x0 + 0.5) / 2 - part.x
        const depth = size - Math.sqrt(dx * dx + dy * dy)
        const at = row * wide + col
        if (depth > depths[at]!) {
          depths[at] = depth
          owners[at] = i
        }
      }
    }
  }
  const scale = Math.max(1, look.girth / 1.7)
  const large = scale > 1.5
  for (let row = 0; row < tall; row++)
    for (let col = 0; col < wide; col++) {
      const depth = depths[row * wide + col]!
      if (depth <= -1.15) continue
      const x = col + x0
      const y = row + y0
      if (depth <= 0) {
        cells.put(x, y, '$')
        continue
      }
      const part = out[owners[row * wide + col]!]!
      // Below the spine is positive, whichever way it goes.
      const under =
        (((y + 0.5 - part.y) * part.alongX - ((x + 0.5) / 2 - part.x) * part.alongY) * (part.alongX < 0 ? -1 : 1)) /
        scale
      // Plump rings with a thin seam between them, a pale belly, a smooth head.
      const neck = 2.9 * scale
      const seam = part.k > neck && (part.k - neck) % (2 * scale) < 0.55 * scale
      const character = large
        ? // Seen from far off, a great body is all light and shade.
          seam
          ? '.'
          : SHADES.charAt(Math.round(clamp(0.62 - (under * scale) / look.girth / 1.7) * (SHADES.length - 1)))
        : part.k < neck
          ? '@'
          : seam
            ? under < 0.5
              ? ':'
              : '.'
            : under < 0.35
              ? '#'
              : '='
      cells.put(x, y, character, look.ink, look.tone)
    }
}

/** Draws the worm with its head `head` pixels along the route, at `time` for what sways. */
export function drawWorm(cells: CellCanvas, way: Route, head: number, time: number, worm: WormLook) {
  const look: Required<WormLook> = { ink: 1, tone: 1, rider: RIDER, seat: 0.36, load: [], seed: 0, speed: 6, ...worm }
  const { length, girth, ink, tone, seed } = look
  if (head < -1 || head > way.length + length + 8) return
  const scale = Math.max(1, girth / 1.7)
  const parts: Part[] = []
  // A great body needs no more parts than a small one.
  for (let k = 0; k <= length; k += 0.5 * scale) {
    const place = placeAt(way, head - k)
    if (place) parts.push({ ...place, k })
  }
  const front = parts[0]
  if (!front) return
  const radius = (k: number) => {
    const at = k / scale
    if (at < 1.5) return girth * (0.8 + 0.27 * at)
    if (at < 3) return girth * (1.2 - 0.13 * (at - 1.5))
    return girth * (k < length * 0.55 ? 1 : mix(1, 0.3, (k - length * 0.55) / (length * 0.45)))
  }
  const leads = front.k === 0

  // Buried, it raises a mound that travels over its head, and grains jump behind it.
  if (leads && front.z < 0)
    for (let c = -8; c <= 6; c++) {
      const lift = 2.1 * Math.exp(-((c + 1) ** 2) / 12)
      if (lift <= 0.25) continue
      const x = front.x * 2 + c * way.dir
      const row = Math.floor(front.ground - lift)
      const over = front.ground - lift - row
      for (let y = row + 1; y <= Math.round(front.ground); y++)
        cells.put(x, y, (c + y) % 2 ? ':' : '.', ink * 0.6, tone)
      cells.put(x, row, over < 0.35 ? '"' : over < 0.7 ? '-' : '_', ink, tone)
    }
  for (const part of parts)
    if (part.z < 0 && chance(Math.round(part.x * 2), seed) > 0.72) {
      const jump = chance(Math.round(part.x), 3 + Math.floor(time * 6)) > 0.7 ? 1 : 0
      const grain = chance(Math.round(part.x), 5) > 0.5 ? '.' : ','
      cells.put(part.x * 2, part.ground - jump, grain, ink * 0.55 * (1 - part.k / length), tone)
    }
  // The far lip of each hole lies behind the body.
  for (const crossing of way.crossings) {
    const since = head - crossing.at
    if (since > -1 && since < length + 5)
      cells.stamp(['.-"""""-.'], crossing.x * 2, crossing.y - 0.4, { ink: ink * 0.7, tone })
  }

  drawBody(cells, parts, radius, look)

  if (leads && front.z > -0.6) {
    // Forward along the head and out of its back.
    const at = (forward: number, back: number): [number, number] => {
      const backX = front.alongY * way.dir
      const backY = -front.alongX * way.dir
      return [(front.x + front.alongX * forward + backX * back) * 2, front.y + front.alongY * forward + backY * back]
    }
    const show = ([x, y]: [number, number], character: string) => {
      if (y < front.ground) cells.put(x - 0.5, y - 0.5, character, ink, tone)
    }
    show(at(-0.4 * scale, 0.3 * scale), 'o')
    show(at(-0.4 * scale - 0.5, 0.3 * scale), '$')
    show(at(-0.4 * scale + 0.5, 0.3 * scale), '$')
    // Two feelers that nod as it goes.
    const nod = 0.35 * Math.sin(time * 5)
    show(at(1.6 * scale, 1.4 * scale), way.dir > 0 ? '/' : '\\')
    show(at(2.4 * scale, 2.3 * scale + nod), 'o')
    show(at(0.4 * scale, 1.9 * scale), '|')
    show(at(0.9 * scale, 3 * scale + nod), 'o')
    // On the surface it pushes sand ahead of itself and leaves a wake.
    if (front.z < 1.4 && Math.abs(front.alongY) < 0.35) {
      const push = Math.floor(time * 6) % 2
      cells.stamp([push ? " .:'" : "':. ", '-"-._'], (front.x + way.dir * (girth + 1.4)) * 2, front.ground, {
        ink: ink * 0.8,
        tone,
        flip: way.dir < 0
      })
      const tail = parts.at(-1)!
      for (let i = 0; i < 9; i++) {
        const x = (tail.x - way.dir * i * 1.6) * 2
        cells.put(
          x,
          tail.ground - (chance(i, Math.floor(time * 5)) > 0.75 ? 1 : 0),
          i % 3 ? '~' : '-',
          ink * 0.7 * (1 - i / 9),
          tone
        )
      }
    }
  }

  for (const { sprite, seat } of look.load) {
    const place = placeAt(way, head - length * seat)
    if (!place || place.z < -girth) continue
    const x = (place.x + place.alongY * way.dir * girth * 0.8) * 2
    cells.stamp(sprite, x, place.y - place.alongX * way.dir * girth * 0.8, {
      ink,
      tone,
      ground: place.ground - 1,
      clear: true
    })
  }

  const seat = look.rider && placeAt(way, head - length * look.seat)
  if (look.rider && seat) {
    const backX = seat.alongY * way.dir
    const backY = -seat.alongX * way.dir
    const x = (seat.x + backX * girth * 0.8) * 2
    const y = seat.y + backY * girth * 0.8
    if (front.z > -1.5 && seat.z > -1) {
      // Reins, from the hands to the head.
      const handX = x + 3 * way.dir
      const handY = y - 1
      const headX = (front.x - front.alongX * 1.2 + front.alongY * way.dir * 1.3) * 2
      const headY = front.y - front.alongY * 1.2 - front.alongX * way.dir * 1.3
      for (let i = 1; i < 8; i++) {
        const rowY = mix(handY, headY, i / 8) + Math.sin((i / 8) * Math.PI) * 0.5
        if (rowY < seat.ground - 0.5) cells.put(mix(handX, headX, i / 8), rowY, i % 2 ? '-' : '.', ink * 0.8, tone)
      }
    }
    const frame = look.rider[Math.floor(time * 3 + seed) % look.rider.length]!
    cells.stamp(frame, x, y, { ink, tone, flip: way.dir < 0, ground: seat.ground - 1, clear: true })
  }

  // The near lip, thrown grains and dust where it goes through the surface.
  for (const crossing of way.crossings) {
    const since = head - crossing.at
    if (since < -1 || since > length + 6) continue
    const x = crossing.x * 2
    cells.stamp([since < length ? "'-.,_:_,.-'" : " '-.._..-' "], x, crossing.y + 0.4, { ink: ink * 0.85, tone })
    const age = since / look.speed
    for (let i = 0; i < 16; i++) {
      const thrown = age - (i < 9 ? 0 : (i - 8) * 0.42)
      if (thrown < 0 || thrown > 1.5) continue
      const across = (chance(i, seed + 1) - 0.5) * 11
      const y = crossing.y - (5 + 6 * chance(i, seed + 2)) * thrown + 8 * thrown * thrown
      if (y < crossing.y)
        cells.put(
          x + across * thrown * 2,
          y,
          thrown < 0.4 ? '*' : thrown < 0.9 ? ':' : '.',
          ink * (1 - thrown * 0.4),
          tone
        )
    }
    const spread = age * 1.1
    if (spread >= 0 && spread < 1.6)
      for (const side of [-1, 1])
        cells.stamp(
          PUFF[Math.min(3, Math.floor(spread * 2.6))]!,
          x + side * (5 + spread * 5),
          crossing.y - spread * 0.8,
          {
            ink: ink * (0.75 - spread * 0.3),
            tone
          }
        )
  }
}
