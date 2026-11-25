// Draws the hammerhead from one top-down vector silhouette in the two forms the owner approved on
// 2026-11-21: the Turn sketch in characters (New session) and the Solid app icon as layers.
// Writes apps/desktop/src/components/brand/hammerhead-sketches.ts and apps/desktop/icon-drafts/.
// Run: node scripts/hammerhead-sketches.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { pose, silhouette } from './hammerhead-silhouette.mjs'

// ---------- Rasterizing to ASCII ----------

function inside(polygon, x, y) {
  let hit = false
  for (let i = 0, j = polygon.length - 1; i < polygon.length; j = i++) {
    const [xi, yi] = polygon[i]
    const [xj, yj] = polygon[j]
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit
  }
  return hit
}

const insideAny = (posed, x, y) => posed.polygons.some((polygon) => inside(polygon, x, y))

// Ink from faint to dense. A character cell is about twice as tall as it is wide.
const ramp = ' .,:-=+*#%@'
const CELL_ASPECT = 0.5

/** Renders a posed shape (world y up) into `cols` columns over the given world box, cropped to the shark. */
function ascii(posed, { box, cols }) {
  const [x0, y0, x1, y1] = box
  const cw = (x1 - x0) / cols
  const ch = cw / CELL_ASPECT
  const rows = Math.round((y1 - y0) / ch)
  const coverage = []
  const sub = [0.2, 0.5, 0.8]
  for (let r = 0; r < rows; r++) {
    const row = []
    for (let c = 0; c < cols; c++) {
      let hits = 0
      for (const u of sub) for (const v of sub) if (insideAny(posed, x0 + (c + u) * cw, y1 - (r + v) * ch)) hits++
      row.push(hits / 9)
    }
    coverage.push(row)
  }
  // Depth: distance to the nearest empty cell, in world units, so thick parts read as volume.
  const empty = []
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) if (coverage[r][c] < 0.5) empty.push([c * cw, r * ch])
  let maxDepth = 0
  const depth = coverage.map((row, r) =>
    row.map((value, c) => {
      if (value < 0.5) return 0
      let best = Infinity
      for (const [ex, ey] of empty) best = Math.min(best, (ex - c * cw) ** 2 + (ey - r * ch) ** 2)
      best = Math.sqrt(best)
      maxDepth = Math.max(maxDepth, best)
      return best
    })
  )
  const lines = coverage.map((row, r) =>
    row
      .map((value, c) => {
        const x = x0 + (c + 0.5) * cw
        const y = y1 - (r + 0.5) * ch
        if (posed.eyes.some((eye) => (eye.x - x) ** 2 + (eye.y - y) ** 2 < eye.r ** 2) && value > 0.3) return 'o'
        if (value < 0.12) return ' '
        const level = value * (0.18 + 0.82 * (depth[r][c] / maxDepth) ** 0.6)
        return ramp[Math.max(1, Math.min(ramp.length - 1, Math.round(level * (ramp.length - 1))))]
      })
      .join('')
      .replace(/\s+$/, '')
  )
  while (lines.length && !lines[0]) lines.shift()
  while (lines.length && !lines.at(-1)) lines.pop()
  const indent = Math.min(...lines.filter(Boolean).map((line) => line.length - line.trimStart().length))
  return lines.map((line) => line.slice(indent)).join('\n')
}

/** The posed shape's bounds with a small margin. */
function fit(posed, margin = 0.02) {
  const points = posed.polygons.flat()
  const xs = points.map((point) => point[0])
  const ys = points.map((point) => point[1])
  return [Math.min(...xs) - margin, Math.min(...ys) - margin, Math.max(...xs) + margin, Math.max(...ys) + margin]
}

/** Poses the shape so the middle of its head (between the eyes) lands on `head`. */
function poseHeadAt(source, options, head) {
  const probe = pose(source, { ...options, at: [0, 0] })
  const mid = [(probe.eyes[0].x + probe.eyes[1].x) / 2, (probe.eyes[0].y + probe.eyes[1].y) / 2]
  return pose(source, { ...options, at: [head[0] - mid[0], head[1] - mid[1]] })
}

// ---------- The Turn sketch, for the New session canvas ----------

const turnPose = pose(silhouette(), { line: 'turn', angle: -0.1 })
const turn = ascii(turnPose, { box: fit(turnPose), cols: 104 })

// ---------- The Solid icon, as layers for macOS appearances ----------
// macOS 26 draws Clear and Tinted icons itself from the icon's layers, so the shark is one
// foreground layer whose eyes are real holes (the glass shows through them), over a background.
// The icon uses a bolder build than the sketch, so it survives Dock sizes.

const S = 1024
const bold = silhouette({ span: 0.2, chordScale: 1.45, bodyScale: 1.25, eyeR: 0.02 })
// The head reaches the middle; the body leaves through the right edge.
const iconPose = poseHeadAt(bold, { flip: true, scale: 1500 }, [400, 512])

function layerPaths(posed) {
  const point = ([x, y]) => `${x.toFixed(1)} ${(S - y).toFixed(1)}`
  const circle = ({ x, y, r }) => {
    const points = []
    for (let k = 0; k < 32; k++)
      points.push([x + r * Math.cos((2 * Math.PI * k) / 32), y + r * Math.sin((2 * Math.PI * k) / 32)])
    return `M${points.map(point).join('L')}Z`
  }
  const paths = posed.polygons.map((polygon) => `M${polygon.map(point).join('L')}Z`)
  // The head is part 1; its path carries the eyes as subpaths, cut out by the even-odd rule.
  return { parts: paths.filter((_, index) => index !== 1), head: paths[1] + posed.eyes.map(circle).join('') }
}

const layers = layerPaths(iconPose)

const draftDir = fileURLToPath(new URL('../apps/desktop/icon-drafts/', import.meta.url))
mkdirSync(draftDir, { recursive: true })
writeFileSync(
  `${draftDir}hammerhead-foreground.svg`,
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${S} ${S}">
  <!-- Sphyrna icon foreground (draft): the Solid hammerhead, eyes cut out. White, for Icon Composer. -->
  <g fill="#ffffff">
${layers.parts.map((d) => `    <path d="${d}"/>`).join('\n')}
    <path fill-rule="evenodd" d="${layers.head}"/>
  </g>
</svg>
`
)
writeFileSync(
  `${draftDir}hammerhead-background.svg`,
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${S} ${S}">
  <!-- Sphyrna icon background (draft): near-black with a soft light from the top left. -->
  <defs>
    <radialGradient id="sheen" cx="30%" cy="10%" r="95%">
      <stop offset="0%" stop-color="#3a3a3a"/>
      <stop offset="100%" stop-color="#161616"/>
    </radialGradient>
  </defs>
  <rect width="${S}" height="${S}" fill="url(#sheen)"/>
</svg>
`
)

writeFileSync(
  fileURLToPath(new URL('../apps/desktop/src/components/brand/hammerhead-sketches.ts', import.meta.url)),
  `// Generated by scripts/hammerhead-sketches.mjs. Do not edit by hand.
// The hammerhead drawn from one top-down silhouette, in the forms approved on 2026-11-21.

/** The Turn sketch: the body on an arc, the head swinging up. Drawn above the New session composer. */
export const hammerheadTurn = ${JSON.stringify(turn)}

/**
 * The Solid icon's foreground layer on a 1024 unit, y-down canvas (also in apps/desktop/icon-drafts/):
 * the parts, and the head with its eyes as even-odd holes.
 */
export const hammerheadLayers = ${JSON.stringify(layers, null, 2)} as const
`
)
console.log(turn)
