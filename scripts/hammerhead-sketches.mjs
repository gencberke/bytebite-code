// Draws the hammerhead from one top-down vector silhouette: the two forms the owner approved on
// 2026-11-21, the Turn sketch in characters (New session) and the Solid app icon as layers, and
// ByteBite's other poses in characters (pending, GEN-271). The characters come from ascii-raster.mjs.
// Writes apps/desktop/src/components/brand/hammerhead-sketches.ts and apps/desktop/icon-drafts/.
// Run: node scripts/hammerhead-sketches.mjs
import { mkdirSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { ascii, fit } from './ascii-raster.mjs'
import { pose, silhouette } from './hammerhead-silhouette.mjs'
/** Poses the shape so the middle of its head (between the eyes) lands on `head`. */
function poseHeadAt(source, options, head) {
  const probe = pose(source, { ...options, at: [0, 0] })
  const mid = [(probe.eyes[0].x + probe.eyes[1].x) / 2, (probe.eyes[0].y + probe.eyes[1].y) / 2]
  return pose(source, { ...options, at: [head[0] - mid[0], head[1] - mid[1]] })
}

// ---------- The Turn sketch, for the New session canvas ----------

const turnPose = pose(silhouette(), { line: 'turn', angle: -0.1 })
const turn = ascii(turnPose, { box: fit(turnPose), cols: 104 })

// ---------- ByteBite's poses (pending, GEN-271) ----------
// Each pose in two builds: a fine one for the `hero` size and a bolder one, in fewer columns, for
// the `mark` size. No faces: mood comes from the pose and at most one small mark beside the animal.

// A build fixes the size of a character cell in body lengths, so every pose shows the animal at
// one scale and the columns follow from the pose's width.
const builds = {
  hero: { size: 'hero', shape: silhouette(), cell: 1 / 100 },
  mark: { size: 'mark', shape: silhouette({ span: 0.2, chordScale: 1.45, bodyScale: 1.3, eyeR: 0.022 }), cell: 1 / 44 }
}

/** Where marks go: the middle of the head, and the tail's end. */
function landmarks(posed) {
  const head = [(posed.eyes[0].x + posed.eyes[1].x) / 2, (posed.eyes[0].y + posed.eyes[1].y) / 2]
  const [x0, y0, x1, y1] = fit(posed, 0)
  return { head, x0, y0, x1, y1 }
}

// `markScale` enlarges a pose whose bold build would otherwise come out small at the `mark` size
// (a curled or end-on body); the fine build keeps one scale with the Turn.
const poses = {
  // Straight and level, a few bubbles behind.
  glide: {
    line: 'glide',
    angle: 0,
    marks: ({ x0, head }) => [
      { text: 'o', at: [x0, head[1]], offset: [-2, -1] },
      { text: '.', at: [x0, head[1]], offset: [-4, -2] },
      { text: 'o', at: [x0, head[1]], offset: [-6, -1] }
    ]
  },
  // Straight and low, a `z` above.
  rest: {
    line: 'rest',
    // Undoes the tail's bend, so the head lies square to the frame: the hammer reads as one bar.
    angle: 0.405,
    marks: ({ head, y1 }) => [
      { text: 'z', at: [head[0], y1], offset: [-1, -2] },
      { text: 'z', at: [head[0], y1], offset: [1, -3] }
    ]
  },
  // A tight turn, nose near tail: the head up, the body curled round beneath it.
  circle: { line: 'circle', angle: -3.71, markScale: 1.4, marks: () => [] },
  // Head down and away: pointing out through the bottom, growing smaller as it goes.
  dive: { line: 'dive', angle: -1.45, markScale: 1.3, marks: () => [] },
  // Head toward the reader, larger than the body behind it, with a `!`.
  rise: {
    line: 'rise',
    angle: 1.03,
    markScale: 1.3,
    marks: ({ x1, y1 }) => [{ text: '!', at: [x1, y1], offset: [2, 0] }]
  }
}

function drawPose({ line, angle, markScale = 1, marks }, { shape, cell, size }) {
  const posed = pose(shape, { line, angle, scale: size === 'mark' ? markScale : 1 })
  const box = fit(posed)
  return ascii(posed, { box, cols: Math.round((box[2] - box[0]) / cell), marks: marks(landmarks(posed)) })
}

const bytebitePoses = Object.fromEntries(
  Object.entries(poses).map(([name, definition]) => [
    name,
    { hero: drawPose(definition, builds.hero), mark: drawPose(definition, builds.mark) }
  ])
)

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
  <!-- ByteBite Code icon foreground (draft): the Solid hammerhead, eyes cut out. White, for Icon Composer. -->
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
  <!-- ByteBite Code icon background (draft): near-black with a soft light from the top left. -->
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
 * ByteBite's poses besides the Turn (pending, GEN-271), each in a fine build for \`hero\` and a
 * bolder build in fewer columns for \`mark\`. Glide, Rest, Circle, Dive and Rise.
 */
export const bytebitePoses = ${JSON.stringify(bytebitePoses, null, 2)} as const

/**
 * The Solid icon's foreground layer on a 1024 unit, y-down canvas (also in apps/desktop/icon-drafts/):
 * the parts, and the head with its eyes as even-odd holes.
 */
export const hammerheadLayers = ${JSON.stringify(layers, null, 2)} as const
`
)
if (!process.env.POSE) console.log(turn)
for (const [name, drawn] of Object.entries(bytebitePoses).filter(
  ([name]) => !process.env.POSE || name === process.env.POSE
))
  for (const [size, text] of Object.entries(drawn)) console.log(`\n${name} ${size}\n${text}`)
