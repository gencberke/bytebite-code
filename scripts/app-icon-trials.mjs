// DRAFT (GEN-271), not approved: redraws the app icon from ByteBite's own silhouette
// (hammerhead-silhouette.mjs), the one the ocean scene and the crew are drawn from.
// Writes SVG trials for brand/app-icon-trials.fixture.tsx. The app's icon is unchanged (D-87).
// Run: node scripts/app-icon-trials.mjs
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { inside } from './ascii-raster.mjs'
import { pose, silhouette } from './hammerhead-silhouette.mjs'

const SIZE = 1024
const TILE = { at: 100, size: 824, radius: 185 }
const DARK = { top: '#1b1d21', bottom: '#060708', ink: '#f2f3f4' }
const LIGHT = { top: '#ffffff', bottom: '#dfe2e6', ink: '#101214' }

/** Poses the shape and fits it into a box of the canvas, y down. */
function place(options, { width, height = width, cx = SIZE / 2, cy = SIZE / 2, shape = silhouette(options.shape) }) {
  const posed = pose(shape, options)
  const points = posed.polygons.flat()
  const xs = points.map(([x]) => x)
  const ys = points.map(([, y]) => y)
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const scale = Math.min(width / (x1 - x0), height / (y1 - y0))
  const to = ([x, y]) => [cx + (x - (x0 + x1) / 2) * scale, cy - (y - (y0 + y1) / 2) * scale]
  return {
    scale,
    polygons: posed.polygons.map((polygon) => polygon.map(to)),
    eyes: posed.eyes.map((eye) => {
      const [x, y] = to([eye.x, eye.y])
      return { x, y, r: eye.r * scale }
    }),
    /** A point of the body (s along, n across) on the canvas. */
    point: (s, n) => {
      const [probe] = pose({ polygons: [[[s, n]]], eyes: [] }, options).polygons
      return to(probe[0])
    }
  }
}

const f = (value) => Math.round(value * 10) / 10
const path = (points, close = true) => 'M' + points.map(([x, y]) => `${f(x)} ${f(y)}`).join('L') + (close ? 'Z' : '')
const shapePath = (drawn) => drawn.polygons.map((polygon) => `<path d="${path(polygon)}"/>`).join('')

/** Three gill slits on each side, cut through the body behind the head. */
const gills = (drawn, color) =>
  [1, -1]
    .flatMap((side) =>
      [0.8, 0.765, 0.73].map((s) =>
        path(
          [0.022, 0.034, 0.046, 0.056].map((n, i) => drawn.point(s - i * 0.006, side * n)),
          false
        )
      )
    )
    .map(
      (d) =>
        `<path d="${d}" fill="none" stroke="${color}" stroke-width="${f(drawn.scale * 0.009)}" stroke-linecap="round"/>`
    )
    .join('')
const eyes = (drawn, color, grow = 1) =>
  drawn.eyes.map(({ x, y, r }) => `<circle cx="${f(x)}" cy="${f(y)}" r="${f(r * grow)}" fill="${color}"/>`).join('')

const svg = (tone, body) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${SIZE} ${SIZE}">
<defs><linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop stop-color="${tone.top}"/><stop offset="1" stop-color="${tone.bottom}"/></linearGradient><clipPath id="clip"><rect x="${TILE.at}" y="${TILE.at}" width="${TILE.size}" height="${TILE.size}" rx="${TILE.radius}"/></clipPath></defs>
<rect x="${TILE.at}" y="${TILE.at}" width="${TILE.size}" height="${TILE.size}" rx="${TILE.radius}" fill="url(#tile)"/>
<g clip-path="url(#clip)">${body}</g>
<rect x="${TILE.at + 2}" y="${TILE.at + 2}" width="${TILE.size - 4}" height="${TILE.size - 4}" rx="${TILE.radius - 2}" fill="none" stroke="${tone === LIGHT ? '#000' : '#fff'}" stroke-opacity=".1" stroke-width="4"/>
</svg>
`

const bold = { span: 0.2, chordScale: 1.35, bodyScale: 1.25, eyeR: 0.017 }
const swimming = { line: 'turn', angle: 0.72, shape: bold }

// ---------- 1. Silhouette: one flat shape, gills and eyes cut out ----------
function flat(tone) {
  const drawn = place(swimming, { width: 720 })
  return svg(
    tone,
    `<g fill="${tone.ink}">${shapePath(drawn)}</g>${gills(drawn, tone.bottom)}${eyes(drawn, tone.bottom)}`
  )
}

// ---------- 2. Current: lines of water that swell where the animal is ----------
function current(tone) {
  const drawn = place(swimming, { width: 740 })
  const within = (x, y) => drawn.polygons.some((polygon) => inside(polygon, x, y))
  const STEP = 8
  const cells = Math.ceil(SIZE / STEP) + 1
  const grid = Array.from({ length: cells }, (_, r) =>
    Array.from({ length: cells }, (_, c) => within(c * STEP, r * STEP))
  )
  // How deep a point lies in the body, to 44 units: thick parts draw thick lines.
  const depth = (x, y) => {
    if (!within(x, y)) return 0
    let best = 44
    const c0 = Math.round(x / STEP)
    const r0 = Math.round(y / STEP)
    for (let r = r0 - 6; r <= r0 + 6; r++)
      for (let c = c0 - 6; c <= c0 + 6; c++)
        if (grid[r]?.[c] === false) best = Math.min(best, Math.hypot(c * STEP - x, r * STEP - y))
    return best
  }
  const lines = []
  const water = []
  const GAP = 27
  for (let base = TILE.at - GAP; base < TILE.at + TILE.size + GAP * 2; base += GAP) {
    const top = []
    const bottom = []
    for (let x = TILE.at; x <= TILE.at + TILE.size; x += 5) {
      const y = base + 9 * Math.sin(x / 95 + base / 130) + 4 * Math.sin(x / 41 - base / 70)
      const d = depth(x, y)
      const half = d ? 6 + 5.5 * Math.min(1, d / 30) : 0
      top.push([x, y - half])
      bottom.push([x, y + half])
    }
    water.push(
      path(
        top.map(([x, y], i) => [x, (y + bottom[i][1]) / 2]),
        false
      )
    )
    lines.push(`<path d="${path([...top, ...bottom.reverse()])}"/>`)
  }
  return svg(
    tone,
    `<path d="${water.join('')}" fill="none" stroke="${tone.ink}" stroke-opacity=".3" stroke-width="2.5"/><g fill="${tone.ink}">${lines.join('')}</g>${eyes(drawn, tone.ink, 1.5)}${eyes(drawn, tone.bottom, 0.9)}`
  )
}

// ---------- 3. Head: the hammer fills the tile, the body runs out below ----------
/** Scaled by the head, not the whole animal: the hammer spans the tile with a margin. */
function closeUp({ scale, y, ...shape }) {
  const drawn = place({ line: 'straight', angle: Math.PI / 2 }, { width: 1, shape: silhouette(shape) })
  const grow = scale / drawn.scale
  const [hx, hy] = drawn.point(0.95, 0)
  const to = ([x, at]) => [SIZE / 2 + (x - hx) * grow, y + (at - hy) * grow]
  return {
    scale,
    polygons: drawn.polygons.map((polygon) => polygon.map(to)),
    eyes: drawn.eyes.map(({ x, y: at, r }) => ({ x: to([x, at])[0], y: to([x, at])[1], r: r * grow })),
    point: (s, n) => to(drawn.point(s, n))
  }
}
function head(tone) {
  const big = closeUp({ scale: 1460, y: 425, span: 0.2, chordScale: 1.4, bodyScale: 1.1, eyeR: 0.017 })
  return svg(tone, `<g fill="${tone.ink}">${shapePath(big)}</g>${gills(big, tone.bottom)}${eyes(big, tone.bottom)}`)
}

// ---------- 4. Characters: the ocean scene's own ink, coarse enough for an icon ----------
function characters(tone) {
  const drawn = closeUp({ scale: 1460, y: 425, span: 0.2, chordScale: 1.7, bodyScale: 1.1, eyeR: 0.02 })
  const within = (x, y) => drawn.polygons.some((polygon) => inside(polygon, x, y))
  const W = 21
  const H = 32
  const ramp = ':=+*#%@'
  const text = []
  for (let y = TILE.at; y < TILE.at + TILE.size; y += H)
    for (let x = TILE.at; x < TILE.at + TILE.size; x += W) {
      let hits = 0
      let around = 0
      for (const u of [0.2, 0.5, 0.8]) for (const v of [0.2, 0.5, 0.8]) if (within(x + u * W, y + v * H)) hits++
      for (let a = 0; a < 12; a++)
        if (within(x + W / 2 + 38 * Math.cos((a * Math.PI) / 6), y + H / 2 + 38 * Math.sin((a * Math.PI) / 6))) around++
      if (hits < 3 || drawn.eyes.some((eye) => Math.hypot(x + W / 2 - eye.x, y + H / 2 - eye.y) < 24)) continue
      const level = (hits / 9) * (0.35 + 0.65 * (around / 12))
      const glyph = ramp[Math.min(ramp.length - 1, Math.floor(level * ramp.length))]
      text.push(`<text x="${x + W / 2}" y="${y + H * 0.78}">${glyph}</text>`)
    }
  return svg(
    tone,
    `<g fill="${tone.ink}" font-family="SF Mono, Menlo, monospace" font-weight="700" font-size="34" text-anchor="middle">${text.join('')}</g>`
  )
}

const trials = {
  flat: flat(DARK),
  'flat-light': flat(LIGHT),
  current: current(DARK),
  'current-light': current(LIGHT),
  head: head(DARK),
  'head-light': head(LIGHT),
  characters: characters(DARK),
  'characters-light': characters(LIGHT)
}
for (const [name, drawing] of Object.entries(trials)) {
  writeFileSync(
    fileURLToPath(new URL(`../apps/desktop/src/fixtures/assets/icon-trials/${name}.svg`, import.meta.url)),
    drawing
  )
}
