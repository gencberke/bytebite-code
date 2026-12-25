// Writes the ocean scene's shapes (GEN-271, GEN-272) into its scene file.
//
// Each swimmer is a silhouette from above in body coordinates, like the hammerhead: s runs along
// the body from the tail (0) to the head (1), n is lateral. The app draws them from the scene file.
//
// Writes `shapes` in apps/desktop/src/components/brand/scenes/ocean.json; its field, cast and
// moments are edited there. Run: node scripts/ocean-shapes.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { format, resolveConfig } from 'prettier'
import { bezier, catmullRom, mirror, silhouette } from './hammerhead-silhouette.mjs'

const both = (polygon) => [polygon, mirror(polygon)]

function ellipse([s, n], rs, rn, steps = 32) {
  return Array.from({ length: steps }, (_, k) => {
    const a = (2 * Math.PI * k) / steps
    return [s + rs * Math.cos(a), n + rn * Math.sin(a)]
  })
}

function manta() {
  // One wing: the leading edge sweeps out from the head, the trailing edge curves back to the tail.
  const wing = [...bezier([0.92, 0], [0.9, 0.3], [0.52, 0.5]), ...bezier([0.52, 0.5], [0.45, 0.2], [0.28, 0]).slice(1)]
  const horn = [
    [0.88, 0.05],
    [1, 0.075],
    [1, 0.115],
    [0.88, 0.125]
  ]
  const tail = [
    [0.3, 0.014],
    [0, 0],
    [0.3, -0.014]
  ]
  return { polygons: [[...wing, ...mirror(wing)], ...both(horn), tail], eyes: [] }
}

function turtle() {
  const front = [
    ...bezier([0.66, 0.13], [0.72, 0.36], [0.5, 0.44]),
    ...bezier([0.5, 0.44], [0.6, 0.28], [0.56, 0.16]).slice(1)
  ]
  const rear = [
    ...bezier([0.3, 0.12], [0.2, 0.2], [0.14, 0.24]),
    ...bezier([0.14, 0.24], [0.22, 0.14], [0.28, 0.08]).slice(1)
  ]
  return {
    polygons: [ellipse([0.5, 0], 0.24, 0.19), ellipse([0.8, 0], 0.07, 0.055), ...both(front), ...both(rear)],
    eyes: []
  }
}

function fish() {
  const profile = catmullRom(
    [
      [0.25, 0.004],
      [0.35, 0.07],
      [0.55, 0.11],
      [0.75, 0.09],
      [0.92, 0.03],
      [0.97, 0.002]
    ],
    6
  )
  const tail = [
    [0.3, 0],
    [0.08, 0.12],
    [0.14, 0],
    [0.08, -0.12]
  ]
  return { polygons: [[...profile, ...mirror(profile)], tail], eyes: [] }
}

// The hammerhead's hammer is wider and deeper than the sketch's build, so it reads as a hammer
// across the body at the scene's sizes rather than as an arrowhead; the body keeps its width.
const swimmers = {
  hammerhead: silhouette({ span: 0.22, chordScale: 1.4, eyeR: 0.014 }),
  manta: manta(),
  turtle: turtle(),
  fish: fish()
}

const round = (value) => Number(value.toFixed(5))
const shapes = Object.fromEntries(
  Object.entries(swimmers).map(([name, { polygons, eyes }]) => [
    name,
    [
      ...polygons.map((polygon) => ({ polygon: polygon.map((point) => point.map(round)) })),
      ...eyes.map(({ s, n, r }) => ({ ellipse: [s, n, r, r].map(round), cut: true }))
    ]
  ])
)

const file = new URL('../apps/desktop/src/components/brand/scenes/ocean.json', import.meta.url)
const scene = { ...JSON.parse(readFileSync(file, 'utf8')), shapes }
const options = { ...(await resolveConfig(file)), parser: 'json' }
writeFileSync(file, await format(JSON.stringify(scene), options))
