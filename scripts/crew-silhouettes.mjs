// The crew's silhouettes (docs/plans/ascii-character-family.md, The crew), each drawn once and used
// by the ocean scene's sprite sheet and the drawings. Same body coordinates as the hammerhead
// (hammerhead-silhouette.mjs): s runs from the tail (0) to the head (1); n is across the body,
// or up for a member seen from the side. A member is
// `{ view, polygons, holes, dense, eyes }`: `holes` are cut out of the fill, `dense` is drawn
// heavier than the body, and each eye is a dot of radius `r`.
import { bezier, catmullRom, mirror } from './hammerhead-silhouette.mjs'

/** A closed ellipse around `center` with radii `along` and `across`. */
function ellipse([s, n], along, across, steps = 40) {
  return Array.from({ length: steps }, (_, k) => {
    const angle = (2 * Math.PI * k) / steps
    return [s + along * Math.cos(angle), n + across * Math.sin(angle)]
  })
}

/** A shape and its mirror image across the body's axis. */
const both = (polygon) => [polygon, mirror(polygon)]

/** A whole outline from its half on the positive side, which runs from the tail to the head. */
const closed = (half) => [...half, ...mirror(half)]

/**
 * A band of tapering width along `line`, as one outline: `width(t)` is its half-width at the share
 * `t` of the way along.
 */
function stroke(line, width) {
  const left = []
  const right = []
  for (let k = 0; k < line.length; k++) {
    const before = line[Math.max(k - 1, 0)]
    const after = line[Math.min(k + 1, line.length - 1)]
    const ds = after[0] - before[0]
    const dn = after[1] - before[1]
    const length = Math.hypot(ds, dn) || 1
    const w = width(k / (line.length - 1))
    left.push([line[k][0] - (dn / length) * w, line[k][1] + (ds / length) * w])
    right.push([line[k][0] + (dn / length) * w, line[k][1] - (ds / length) * w])
  }
  return [...left, ...right.reverse()]
}

/** A path that starts at `from` heading `angle` and turns by `curl` radians over `length`. */
function curling(from, angle, length, curl, steps = 24) {
  const points = [from]
  let [s, n] = from
  for (let k = 1; k <= steps; k++) {
    const heading = angle + curl * (k / steps) ** 1.6
    s += (Math.cos(heading) * length) / steps
    n += (Math.sin(heading) * length) / steps
    points.push([s, n])
  }
  return points
}

/** A swept fin from `root` (front, back) out to `tip`. */
function fin(front, tip, back, bow = 0.04) {
  return [
    ...bezier(front, [(front[0] + tip[0]) / 2 + bow, (front[1] + tip[1]) / 2 + bow], tip),
    ...bezier(tip, [(tip[0] + back[0]) / 2, (tip[1] + back[1]) / 2 - bow / 2], back).slice(1)
  ]
}

/** A forked tail from the stalk at `s`, `spread` across and `reach` back. */
function forkedTail(s, width, spread, reach) {
  return [
    ...bezier([s, width], [s - reach * 0.55, spread * 0.6], [s - reach, spread]),
    ...bezier([s - reach, spread], [s - reach * 0.45, spread * 0.25], [s - reach * 0.3, 0]).slice(1),
    ...bezier([s - reach * 0.3, 0], [s - reach * 0.45, -spread * 0.25], [s - reach, -spread]).slice(1),
    ...bezier([s - reach, -spread], [s - reach * 0.55, -spread * 0.6], [s, -width]).slice(1)
  ]
}

/** Manta: diamond wings, two horns ahead, a whip tail. */
function manta() {
  const wing = [
    [0.27, 0],
    [0.3, 0.06],
    ...bezier([0.3, 0.06], [0.44, 0.2], [0.5, 0.47]).slice(1),
    ...bezier([0.5, 0.47], [0.7, 0.34], [0.84, 0.1]).slice(1),
    [0.86, 0.06],
    [0.84, 0]
  ]
  // The horns reach ahead from the head's corners and curl in, with open water between them.
  const horn = [
    [0.82, 0.06],
    ...bezier([0.84, 0.1], [0.96, 0.1], [1, 0.05]),
    ...bezier([1, 0.05], [0.94, 0.06], [0.85, 0.045]).slice(1)
  ]
  const tail = [
    [0.3, 0.014],
    [0, 0.004],
    [0, -0.004],
    [0.3, -0.014]
  ]
  // Five gill slits each side, cut out of the underside's pale line, read from above as seams.
  const gills = [0, 1, 2, 3, 4].map((k) => {
    const s = 0.62 + 0.035 * k
    return stroke(
      [
        [s, 0.055],
        [s + 0.012, 0.1]
      ],
      () => 0.006
    )
  })
  return {
    view: 'above',
    polygons: [closed(wing), ...both(horn), tail],
    holes: [...gills, ...gills.map(mirror)],
    eyes: [
      { s: 0.81, n: 0.08, r: 0.014 },
      { s: 0.81, n: -0.08, r: 0.014 }
    ]
  }
}

/** Tide, sea turtle: an oval shell with its seams cut out, four flippers and a head. */
function tide() {
  const shell = ellipse([0.5, 0], 0.27, 0.2)
  const head = ellipse([0.86, 0], 0.075, 0.055)
  const neck = [
    [0.72, 0.04],
    [0.8, 0.035],
    [0.8, -0.035],
    [0.72, -0.04]
  ]
  const front = fin([0.68, 0.13], [0.5, 0.37], [0.6, 0.16], 0.07)
  const rear = fin([0.34, 0.12], [0.18, 0.23], [0.28, 0.07], 0.02)
  const tail = [
    [0.25, 0.025],
    [0.17, 0],
    [0.25, -0.025]
  ]
  const seam = (line) => stroke(line, () => 0.009)
  const holes = [
    seam([
      [0.3, 0],
      [0.7, 0]
    ]),
    seam(
      catmullRom(
        [
          [0.33, 0.1],
          [0.5, 0.115],
          [0.67, 0.1]
        ],
        8
      )
    ),
    seam(
      catmullRom(
        [
          [0.33, -0.1],
          [0.5, -0.115],
          [0.67, -0.1]
        ],
        8
      )
    ),
    seam([
      [0.43, -0.17],
      [0.43, 0.17]
    ]),
    seam([
      [0.57, -0.17],
      [0.57, 0.17]
    ])
  ]
  return {
    view: 'above',
    polygons: [shell, head, neck, ...both(front), ...both(rear), tail],
    holes,
    eyes: [
      { s: 0.89, n: 0.035, r: 0.012 },
      { s: 0.89, n: -0.035, r: 0.012 }
    ]
  }
}

/** Kali, octopus: a round mantle leading, eight arms trailing and curling at their ends. */
function kali() {
  const mantle = ellipse([0.76, 0], 0.22, 0.16)
  const head = ellipse([0.53, 0], 0.09, 0.11)
  const arms = [0.12, 0.34, 0.6, 0.9].flatMap((spread, k) => {
    const length = [0.5, 0.46, 0.4, 0.33][k]
    const curl = [0.9, 1.3, 1.8, 2.4][k]
    const arm = (side) =>
      stroke(
        curling([0.5, side * 0.03 * (k + 1)], Math.PI - side * spread, length, -side * curl),
        (t) => 0.032 * (1 - t) + 0.006
      )
    return [arm(1), arm(-1)]
  })
  return {
    view: 'above',
    polygons: [mantle, head, ...arms],
    eyes: [
      { s: 0.56, n: 0.08, r: 0.016 },
      { s: 0.56, n: -0.08, r: 0.016 }
    ]
  }
}

/** Puff, pufferfish: a ball ringed with short spikes, a small fan of a tail. */
function puff() {
  const spikes = 26
  const ball = Array.from({ length: spikes * 2 }, (_, k) => {
    const angle = (Math.PI * k) / spikes
    const radius = k % 2 ? 0.3 : 0.355
    return [0.55 + radius * Math.cos(angle), radius * Math.sin(angle)]
  })
  const tail = [
    [0.28, 0.03],
    ...bezier([0.2, 0.09], [0.08, 0.1], [0.06, 0]).slice(0),
    ...bezier([0.06, 0], [0.08, -0.1], [0.2, -0.09]).slice(1),
    [0.28, -0.03]
  ]
  const pectoral = fin([0.6, 0.29], [0.52, 0.38], [0.53, 0.29], 0.01)
  return {
    view: 'above',
    polygons: [ball, tail, ...both(pectoral)],
    eyes: [
      { s: 0.7, n: 0.14, r: 0.035 },
      { s: 0.7, n: -0.14, r: 0.035 }
    ]
  }
}

/** Bala, whale shark: a broad, blunt head, a long body and spots cut out of the fill. */
function bala() {
  const half = catmullRom(
    [
      [0.14, 0.012],
      [0.24, 0.04],
      [0.38, 0.075],
      [0.55, 0.095],
      [0.72, 0.098],
      [0.86, 0.1],
      [0.95, 0.098],
      [0.995, 0.085]
    ],
    6
  ).map(([s, n]) => [s, n * 1.2])
  const body = closed(half)
  const pectoral = fin([0.7, 0.085], [0.5, 0.24], [0.6, 0.08], 0.05)
  const tail = forkedTail(0.16, 0.012, 0.13, 0.17)
  const holes = []
  for (const [s, n] of [
    [0.32, 0.03],
    [0.4, 0],
    [0.4, 0.055],
    [0.48, 0.028],
    [0.56, 0],
    [0.56, 0.06],
    [0.64, 0.03],
    [0.72, 0],
    [0.72, 0.062],
    [0.8, 0.032],
    [0.88, 0]
  ]) {
    holes.push(ellipse([s, n], 0.014, 0.012, 12))
    if (n) holes.push(ellipse([s, -n], 0.014, 0.012, 12))
  }
  return {
    view: 'above',
    polygons: [body, ...both(pectoral), tail],
    holes,
    eyes: [
      { s: 0.97, n: 0.1, r: 0.012 },
      { s: 0.97, n: -0.1, r: 0.012 }
    ]
  }
}

/** Thres, thresher shark: a slim body and a tail as long as the body, swinging as it turns. */
function thres() {
  const half = catmullRom(
    [
      [0.5, 0.012],
      [0.58, 0.035],
      [0.68, 0.055],
      [0.78, 0.06],
      [0.88, 0.05],
      [0.96, 0.03],
      [1, 0.006]
    ],
    6
  )
  const pectoral = fin([0.82, 0.05], [0.66, 0.2], [0.74, 0.05], 0.04)
  const tail = stroke(
    catmullRom(
      [
        [0.52, 0],
        [0.36, 0.02],
        [0.2, 0.06],
        [0.06, 0.11],
        [0, 0.16]
      ],
      8
    ),
    (t) => 0.024 * (1 - t) + 0.007
  )
  const lowerLobe = [
    [0.52, -0.01],
    [0.44, -0.05],
    [0.48, -0.005]
  ]
  return {
    view: 'above',
    polygons: [closed(half), ...both(pectoral), tail, lowerLobe],
    eyes: [
      { s: 0.93, n: 0.028, r: 0.012 },
      { s: 0.93, n: -0.028, r: 0.012 }
    ]
  }
}

/** Reef, reef shark: small, a pointed snout, fin tips darker than the body. */
function reef() {
  const half = catmullRom(
    [
      [0.16, 0.012],
      [0.28, 0.035],
      [0.42, 0.06],
      [0.58, 0.075],
      [0.72, 0.07],
      [0.84, 0.055],
      [0.94, 0.03],
      [1, 0.004]
    ],
    6
  )
  const pectoral = fin([0.7, 0.065], [0.5, 0.2], [0.6, 0.06], 0.04)
  const tail = forkedTail(0.18, 0.012, 0.11, 0.18)
  // The outer part of a fin, around its tip: the points of its outline within `reach` of the tip.
  const tipOf = (outline, [s, n], reach) => outline.filter(([ps, pn]) => Math.hypot(ps - s, pn - n) < reach)
  return {
    view: 'above',
    polygons: [closed(half), ...both(pectoral), tail],
    dense: [...both(tipOf(pectoral, [0.5, 0.2], 0.07)), tipOf(tail, [0, 0.11], 0.08), tipOf(tail, [0, -0.11], 0.08)],
    eyes: [
      { s: 0.9, n: 0.036, r: 0.011 },
      { s: 0.9, n: -0.036, r: 0.011 }
    ]
  }
}

/** Lumo, anglerfish, from the side: a round body, a wide jaw and a lure on a stalk. */
function lumo() {
  const body = ellipse([0.55, 0], 0.3, 0.26)
  const tail = [
    [0.28, 0.05],
    [0.08, 0.16],
    [0.12, 0],
    [0.08, -0.16],
    [0.28, -0.05]
  ]
  const stalk = stroke(
    catmullRom(
      [
        [0.66, 0.24],
        [0.8, 0.4],
        [0.95, 0.4],
        [1.0, 0.3]
      ],
      8
    ),
    () => 0.008
  )
  const lure = ellipse([1.0, 0.27], 0.035, 0.035, 16)
  const jaw = [
    [0.86, 0.02],
    [0.6, -0.06],
    [0.86, -0.15]
  ]
  // Teeth stand in the jaw's opening as small points left in the fill.
  const teeth = [0.66, 0.72, 0.78].flatMap((s) => [
    [
      [s, -0.04 - (s - 0.6) * 0.1],
      [s + 0.02, -0.07],
      [s + 0.04, -0.04 - (s - 0.58) * 0.1]
    ],
    [
      [s, -0.1 + (s - 0.6) * 0.05],
      [s + 0.02, -0.07],
      [s + 0.04, -0.1 + (s - 0.58) * 0.05]
    ]
  ])
  return {
    view: 'side',
    polygons: [body, tail, stalk, lure, ...teeth],
    holes: [jaw],
    dense: [lure],
    eyes: [{ s: 0.74, n: 0.1, r: 0.03 }]
  }
}

/** Nori, seahorse, from the side: an upright S, a snout and a curled tail. */
function nori() {
  const spine = catmullRom(
    [
      [0.5, 0.36],
      [0.47, 0.25],
      [0.56, 0.1],
      [0.55, -0.06],
      [0.46, -0.18]
    ],
    8
  )
  const curl = []
  for (let k = 0; k <= 30; k++) {
    const angle = Math.PI + (k / 30) * 1.7 * Math.PI
    const radius = 0.09 * (1 - 0.55 * (k / 30))
    curl.push([0.53 + radius * Math.cos(angle), -0.2 + radius * Math.sin(angle)])
  }
  const body = stroke([...spine, ...curl.slice(1)], (t) =>
    t < 0.45 ? 0.058 - 0.04 * (t / 0.45) ** 2 : 0.02 * (1 - t) + 0.008
  )
  const head = ellipse([0.53, 0.38], 0.07, 0.055, 24)
  const snout = stroke(
    [
      [0.58, 0.37],
      [0.7, 0.34]
    ],
    (t) => 0.018 - 0.004 * t
  )
  const crown = [
    [0.5, 0.42],
    [0.51, 0.47],
    [0.54, 0.43]
  ]
  const dorsal = fin([0.46, 0.12], [0.39, 0.05], [0.47, 0.02], 0.01)
  return {
    view: 'side',
    polygons: [body, head, snout, crown, dorsal],
    eyes: [{ s: 0.54, n: 0.39, r: 0.016 }]
  }
}

/** The crew in build order (the plan's table). */
export const crew = { manta, tide, kali, puff, bala, thres, reef, lumo, nori }
