// The hammerhead's silhouette from above and the way a silhouette is posed. Shared by the scripts
// that draw it: hammerhead-sketches.mjs (the Turn sketch, ByteBite's poses and the icon) and
// ocean-sprites.mjs.

// ---------- The silhouette, top-down, in body coordinates ----------
// s runs along the body from the tail tip (0) to the front of the head (1); n is lateral.

export function catmullRom(points, samples) {
  const out = []
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(i - 1, 0)]
    const p1 = points[i]
    const p2 = points[i + 1]
    const p3 = points[Math.min(i + 2, points.length - 1)]
    for (let k = 0; k < samples; k++) {
      const t = k / samples
      const t2 = t * t
      const t3 = t2 * t
      out.push(
        [0, 1].map(
          (d) =>
            0.5 *
            (2 * p1[d] +
              (-p0[d] + p2[d]) * t +
              (2 * p0[d] - 5 * p1[d] + 4 * p2[d] - p3[d]) * t2 +
              (-p0[d] + 3 * p1[d] - 3 * p2[d] + p3[d]) * t3)
        )
      )
    }
  }
  out.push(points.at(-1))
  return out
}

export function bezier(a, c, b, samples = 16) {
  const out = []
  for (let k = 0; k <= samples; k++) {
    const t = k / samples
    const u = 1 - t
    out.push([u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]])
  }
  return out
}

export const mirror = (polygon) => polygon.map(([s, n]) => [s, -n]).reverse()

/**
 * `chordScale` thickens the hammer front to back, `bodyScale` widens the body and `eyeR` sizes the
 * eyes: the icon uses a bolder build than the sketches so it survives small sizes.
 */
export function silhouette({ span = 0.19, chordScale = 1, bodyScale = 1, eyeR = 0.011 } = {}) {
  // Body: a spindle, widest just behind the pectorals, narrowing to the tail stalk and the neck.
  const profile = catmullRom(
    [
      [0.1, 0.011],
      [0.17, 0.021],
      [0.26, 0.038],
      [0.36, 0.056],
      [0.46, 0.071],
      [0.56, 0.08],
      [0.64, 0.081],
      [0.72, 0.076],
      [0.8, 0.066],
      [0.86, 0.054],
      [0.9, 0.046],
      [0.93, 0.043]
    ],
    6
  ).map(([s, n]) => [s, n * bodyScale])
  const body = [...profile, ...mirror(profile)]

  // The cephalofoil: a wing across the front, convex ahead with a small notch in the middle,
  // swept back toward rounded tips that carry the eyes.
  const front = (y) => 0.995 - 0.032 * (y / span) ** 2 - 0.011 * Math.exp(-((y / 0.024) ** 2))
  const chord = (y) => chordScale * (0.088 - 0.034 * (y / span) ** 2)
  const rear = (y) => front(y) - chord(y) - 0.018 * (y / span) ** 2
  const steps = 60
  const head = []
  for (let k = 0; k <= steps; k++) {
    const y = -span + (2 * span * k) / steps
    head.push([front(y), y])
  }
  const cap = (y, side) => {
    const f = front(y)
    const r = rear(y)
    const mid = (f + r) / 2
    const radius = (f - r) / 2
    const points = []
    for (let k = 1; k < 12; k++) {
      const a = (Math.PI * k) / 12
      points.push([mid + radius * Math.cos(a), y + side * radius * Math.sin(a)])
    }
    return points
  }
  head.push(...cap(span, 1))
  for (let k = steps; k >= 0; k--) {
    const y = -span + (2 * span * k) / steps
    head.push([rear(y), y])
  }
  head.push(...cap(-span, -1).reverse())
  const eyeS = (front(span) + rear(span)) / 2
  const eyes = [
    { s: eyeS, n: span - 0.004, r: eyeR },
    { s: eyeS, n: -(span - 0.004), r: eyeR }
  ]

  // Pectoral fins, long and swept back; small pelvic fins; a forked tail.
  const pectoral = [
    ...bezier([0.71, 0.06], [0.665, 0.14], [0.54, 0.185]),
    ...bezier([0.54, 0.185], [0.585, 0.12], [0.6, 0.065]).slice(1)
  ]
  const pelvic = [
    ...bezier([0.41, 0.04], [0.37, 0.08], [0.31, 0.088]),
    ...bezier([0.31, 0.088], [0.335, 0.06], [0.35, 0.035]).slice(1)
  ]
  const tail = [
    ...bezier([0.15, 0.011], [0.07, 0.05], [-0.025, 0.082]),
    ...bezier([-0.025, 0.082], [0.04, 0.03], [0.09, 0.002]).slice(1),
    ...bezier([0.09, 0.002], [0.05, -0.03], [0.015, -0.055]).slice(1),
    ...bezier([0.015, -0.055], [0.08, -0.03], [0.15, -0.011]).slice(1)
  ]

  return { polygons: [body, head, pectoral, mirror(pectoral), pelvic, mirror(pelvic), tail], eyes }
}

// ---------- Posing: bend along a centerline, then place in the frame ----------
// A centerline maps s to a point (x, y) and a heading a; an optional w scales the body across, so
// a part nearer the reader can be drawn larger than a part further away.

/**
 * A centerline from how it bends and how its size changes along s: `bend(s)` is the curvature,
 * `size(s)` the scale across the body (nearer is larger) and `stretch(s)` how much of each step
 * along the body shows (below 1 where the body points toward or away from the reader).
 */
function traced({ bend = () => 0, size = () => 1, stretch = () => 1, from = -0.1, to = 1.1, steps = 600 }) {
  const ds = (to - from) / steps
  const table = [{ x: 0, y: 0, a: 0, w: size(from) }]
  let { x, y, a } = table[0]
  for (let k = 1; k <= steps; k++) {
    const s = from + (k - 0.5) * ds
    a += bend(s) * ds
    const step = size(s) * stretch(s) * ds
    x += step * Math.cos(a)
    y += step * Math.sin(a)
    table.push({ x, y, a, w: size(from + k * ds) })
  }
  return (s) => {
    const t = Math.min(steps, Math.max(0, (s - from) / ds))
    const k = Math.min(steps - 1, Math.floor(t))
    const f = t - k
    const p = table[k]
    const q = table[k + 1]
    return { x: p.x + (q.x - p.x) * f, y: p.y + (q.y - p.y) * f, a: p.a + (q.a - p.a) * f, w: p.w + (q.w - p.w) * f }
  }
}

const centerlines = {
  straight: (s) => ({ x: s, y: 0, a: 0 }),
  // The whole body on an arc: a turn toward its left.
  turn: (s) => {
    const k = 1.6
    const t = s - 0.5
    return { x: Math.sin(k * t) / k, y: (1 - Math.cos(k * t)) / k, a: k * t }
  },
  // Gliding: level, with the slow S of a swimming stroke through the body.
  glide: traced({ bend: (s) => 1.5 * Math.sin(2 * Math.PI * (s - 0.15)) }),
  // Resting: laid out long and still, a slight bend only in the tail, so the head can lie square.
  rest: traced({ bend: (s) => (s < 0.35 ? -0.9 : 0) }),
  // Circling: a tight turn that brings the nose round toward the tail.
  circle: traced({ bend: (s) => (s < 0.7 ? 6.6 : 0) }),
  // Diving: the body bends away and the head, further from the reader, grows smaller.
  dive: traced({
    bend: (s) => 0.9 * (s - 0.5),
    size: (s) => 1 - 0.3 * Math.max(0, s),
    stretch: (s) => 1 - 0.3 * Math.max(0, s)
  }),
  // Rising: the head comes up toward the reader, larger and seen more nose-on than the tail.
  rise: traced({
    bend: (s) => (s < 0.5 ? 0.9 : 0),
    size: (s) => 0.5 + 0.7 * Math.max(0, s) ** 2,
    stretch: () => 0.7
  })
}

export function pose(shape, { line = 'straight', angle = 0, scale = 1, at = [0, 0], flip = false }) {
  const center = centerlines[line]
  const place = ([s, n]) => {
    const c = center(s)
    const across = c.w === undefined ? n : n * c.w
    let x = c.x - across * Math.sin(c.a)
    let y = c.y + across * Math.cos(c.a)
    if (flip) x = -x
    const ca = Math.cos(angle)
    const sa = Math.sin(angle)
    return [at[0] + scale * (x * ca - y * sa), at[1] + scale * (x * sa + y * ca)]
  }
  return {
    polygons: shape.polygons.map((polygon) => polygon.map(place)),
    ...(shape.holes ? { holes: shape.holes.map((hole) => hole.map(place)) } : {}),
    ...(shape.dense ? { dense: shape.dense.map((region) => region.map(place)) } : {}),
    eyes: shape.eyes.map((eye) => {
      const [x, y] = place([eye.s, eye.n])
      const w = center(eye.s).w ?? 1
      return { x, y, r: eye.r * scale * w }
    })
  }
}
