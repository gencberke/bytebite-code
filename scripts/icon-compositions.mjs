// Icon compositions (pending, GEN-271, plan step 8): the bold hammerhead in characters, in a few
// poses for the owner to compare (owner, 2026-11-26: "a clearly recognisable ASCII hammerhead",
// then "try other poses"). Today's Solid pose enters from the right with its head left of center;
// the others are ByteBite's poses, whole and fitted to the tile. Every pose uses one grid across the
// macOS tile (824 units inside the 1024 canvas): bright ink shaded by depth, the eyes open, faint
// water around. Writes apps/desktop/src/components/brand/icon-compositions.ts.
// Run: node scripts/icon-compositions.mjs
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { inside } from './ascii-raster.mjs'
import { pose, silhouette } from './hammerhead-silhouette.mjs'

/** The tile in canvas units (world y up; the tile is centered, so the same box either way). */
const TILE = { x0: 100, y0: 100, size: 824 }
/** Characters across the tile, and the ramp from the ink's edge to its depth. */
const COLS = 40
const RAMP = '+*#%@'
/** The water around the animal, faint, as in the ocean scene. */
const WATER = ' .,:-~'

const bold = silhouette({ span: 0.2, chordScale: 1.45, bodyScale: 1.25, eyeR: 0.02 })

/** Today's Solid icon pose (hammerhead-sketches.mjs): head left of center, the body off the right. */
function today() {
  const probe = pose(bold, { flip: true, scale: 1500, at: [0, 0] })
  const mid = [(probe.eyes[0].x + probe.eyes[1].x) / 2, (probe.eyes[0].y + probe.eyes[1].y) / 2]
  return pose(bold, { flip: true, scale: 1500, at: [400 - mid[0], 512 - mid[1]] })
}

/** A whole pose scaled so its larger side spans `fill` of the tile, centered. */
function fitted(options, fill = 0.84) {
  const probe = pose(bold, { ...options, scale: 1, at: [0, 0] })
  const points = probe.polygons.flat()
  const xs = points.map(([x]) => x)
  const ys = points.map(([, y]) => y)
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const scale = (fill * TILE.size) / Math.max(x1 - x0, y1 - y0)
  return pose(bold, { ...options, scale, at: [512 - scale * ((x0 + x1) / 2), 512 - scale * ((y0 + y1) / 2)] })
}

const POSES = {
  today: { label: "Today's pose", posed: today() },
  glide: { label: 'Glide, rising', posed: fitted({ line: 'glide', angle: 0.62, flip: true }) },
  circle: { label: 'Circle', posed: fitted({ line: 'circle', angle: -3.71 }) },
  dive: { label: 'Dive', posed: fitted({ line: 'dive', angle: -1.45 }) },
  rise: { label: 'Rise', posed: fitted({ line: 'rise', angle: 1.03 }) }
}

function grid(solid, cols = COLS) {
  const covered = (x, y) => solid.polygons.some((polygon) => inside(polygon, x, y))
  const cw = TILE.size / cols
  const ch = cw * 2
  const rows = Math.floor(TILE.size / ch)
  // Rows are centered in the tile; the half row left over is split above and below.
  const top = TILE.y0 + TILE.size - (TILE.size - rows * ch) / 2
  const sub = [0.2, 0.5, 0.8]
  const coverage = []
  for (let r = 0; r < rows; r++) {
    const row = []
    for (let c = 0; c < cols; c++) {
      let hits = 0
      for (const u of sub) for (const v of sub) if (covered(TILE.x0 + (c + u) * cw, top - (r + v) * ch)) hits++
      row.push(hits / 9)
    }
    coverage.push(row)
  }
  // Depth: distance to the nearest empty cell or the tile's edge, so the body reads as volume
  // and the parts that run off the tile stay dense.
  const empty = []
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) if (coverage[r][c] < 0.5) empty.push([c * cw, r * ch])
  let deepest = 0
  const depth = coverage.map((row, r) =>
    row.map((value, c) => {
      if (value < 0.5) return 0
      let best = Infinity
      for (const [x, y] of empty) best = Math.min(best, Math.hypot(x - c * cw, y - r * ch))
      deepest = Math.max(deepest, best)
      return best
    })
  )
  const lines = coverage.map((row, r) =>
    row
      .map((value, c) => {
        const x = TILE.x0 + (c + 0.5) * cw
        const y = top - (r + 0.5) * ch
        // The eyes stay open in the ink, as the Solid icon's holes do.
        if (solid.eyes.some((eye) => Math.hypot(eye.x - x, eye.y - y) < Math.max(eye.r * 1.1, cw * 0.55))) return ' '
        if (value < 0.2) return ' '
        const level = value * (0.55 + 0.45 * (depth[r][c] / deepest) ** 0.5)
        return RAMP[Math.max(0, Math.min(RAMP.length - 1, Math.round(level * (RAMP.length - 1))))]
      })
      .join('')
  )
  // Water in the cells the animal leaves, kept a cell away from its edge so the outline stays clean.
  const near = (r, c) => {
    for (let dr = -1; dr <= 1; dr++)
      for (let dc = -1; dc <= 1; dc++) if ((coverage[r + dr]?.[c + dc] ?? 0) >= 0.2) return true
    return false
  }
  const water = coverage.map((row, r) =>
    row
      .map((_, c) => {
        if (lines[r][c] !== ' ' || near(r, c)) return ' '
        const swell = Math.sin(c * 0.55 + r * 1.7) + Math.sin(c * 0.23 - r * 0.9 + 1.3)
        const level = Math.max(0, Math.min(WATER.length - 1, Math.round((swell + 2) * 0.9) - 1))
        return WATER[level]
      })
      .join('')
  )
  return { cols, top: TILE.y0 + (TILE.size - rows * ch) / 2, rows: lines, water }
}

const drawn = Object.fromEntries(
  Object.entries(POSES).map(([name, { label, posed }]) => [name, { label, ...grid(posed) }])
)

writeFileSync(
  fileURLToPath(new URL('../apps/desktop/src/components/brand/icon-compositions.ts', import.meta.url)),
  `// Generated by scripts/icon-compositions.mjs. Do not edit by hand.

/**
 * The hammerhead in characters (pending, GEN-271), one grid per pose: \`cols\`
 * characters across the 824 unit macOS tile of the 1024 unit canvas, rows of characters twice as
 * tall as wide starting \`top\` units down, from the top row; \`water\` holds the faint water
 * characters around the animal.
 */
export const iconCompositions = ${JSON.stringify(drawn, null, 2)} as const
`
)
for (const [name, { rows }] of Object.entries(drawn)) console.log(`\n${name}\n${rows.join('\n')}`)
