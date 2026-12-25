// A New session scene as data: its field, the shapes drawn over it and where each one goes. Scenes
// are JSON files (scenes/) read here, so a scene can only describe drawings, never run anything.

type Point = readonly [number, number]

/**
 * One piece of a shape, painted in order. It fills; as a `cut` it takes away from what the pieces
 * before it filled; with a `tone` it only shades what they filled, from 0 (empty) through 1 (as
 * the body's own shading) to 2 (twice as dense).
 */
export type ScenePart = { cut: boolean; tone?: number } & (
  | { kind: 'polygon'; points: Point[] }
  | { kind: 'ellipse'; center: Point; radius: Point }
  | { kind: 'line'; points: Point[]; width: number }
)

export type SceneCourse =
  /** Round an ellipse whose center and radii are in shares of the scene's width and height. */
  | { kind: 'loop'; center: Point; radius: Point; reverse: boolean }
  /**
   * Straight across at height `y`, rising and falling by `drift`, entering again after it leaves.
   * `slope` tilts the way in degrees and `spin` turns the figure by degrees each crossing.
   */
  | { kind: 'pass'; y: number; drift: number; direction: 1 | -1; slope: number; spin: number }
  /** In one place, wandering by `drift`, its heading in degrees swaying by `sway`. */
  | { kind: 'hover'; at: Point; drift: number; heading: number; sway: number }

export type SceneFigure = {
  /** The shape's place among the scene's shapes. */
  shape: number
  /** Body length in scene heights. */
  length: number
  /** How strongly it is inked, from 0 to 1: a figure further away is fainter. */
  ink: number
  /** How far the tail swings, in body lengths. */
  wiggle: number
  /** How much of its width a wing beat folds away, from 0 to 1. */
  flap: number
  /** Tail or wing beats a second. */
  beat: number
  /** Drawn by its shading alone, without an outline, as a cloud or a lit sphere is. */
  soft: boolean
  /** Seconds for one round of the course, and where in it the figure starts, in rounds. */
  period: number
  offset: number
  course: SceneCourse
}

export const sceneFields = ['water', 'stars', 'ripples', 'grass', 'wind'] as const
export type SceneField = (typeof sceneFields)[number]

export type Scene = {
  /** What Appearance calls a scene of the user's own; the app's scenes are named there. */
  name?: string
  field: SceneField
  shapes: ScenePart[][]
  /** From the furthest to the nearest: a later figure passes over an earlier one. */
  cast: SceneFigure[]
  /** Composed moments in seconds of scene time; a visit starts from one of them. */
  moments: number[]
}

/**
 * What a scene may cost: every figure is tested in every character cell of a frame, and every point
 * of an `outline`, all shapes together, in every pixel its piece covers when the scene is first drawn.
 */
export const MOST = { shapes: 8, parts: 40, points: 240, outline: 6000, cast: 24, moments: 8 }

/** How many points a smooth outline gets between two of its own. */
const SMOOTHNESS = 8

type Values = Record<string, unknown>

function fail(at: string, why: string): never {
  throw new Error(`${at} ${why}`)
}

function values(value: unknown, at: string): Values {
  if (!value || typeof value !== 'object' || Array.isArray(value)) fail(at, 'must be an object')
  return value as Values
}

function list(value: unknown, at: string, least: number, most: number): unknown[] {
  if (!Array.isArray(value) || value.length < least || value.length > most)
    fail(at, `must be a list of ${least} to ${most}`)
  return value
}

function number(value: unknown, at: string, least: number, most: number, otherwise?: number): number {
  if (value === undefined && otherwise !== undefined) return otherwise
  if (typeof value !== 'number' || !(value >= least && value <= most))
    fail(at, `must be a number from ${least} to ${most}`)
  return value
}

function flag(value: unknown, at: string): boolean {
  if (value !== undefined && typeof value !== 'boolean') fail(at, 'must be true or false')
  return value === true
}

function choice<Choice extends string>(value: unknown, at: string, choices: readonly Choice[]): Choice {
  if (!choices.includes(value as Choice)) fail(at, `must be one of ${choices.join(', ')}`)
  return value as Choice
}

/** Two numbers from `least` to `most`. */
function pair(value: unknown, at: string, least: number, most: number): Point {
  const [a, b] = list(value, at, 2, 2)
  return [number(a, at, least, most), number(b, at, least, most)]
}

const mirrored = (points: Point[]) => points.map(([s, n]): Point => [s, -n])

/** A Catmull-Rom curve through `points`, closed into a loop or open from the first to the last. */
function smooth(points: Point[], closed: boolean): Point[] {
  const count = points.length
  const at = (i: number) => points[closed ? (i + count) % count : Math.min(count - 1, Math.max(0, i))]!
  const out: Point[] = []
  for (let i = 0; i < (closed ? count : count - 1); i++) {
    const [p0, p1, p2, p3] = [at(i - 1), at(i), at(i + 1), at(i + 2)]
    for (let k = 0; k < SMOOTHNESS; k++) {
      const t = k / SMOOTHNESS
      const along = (d: 0 | 1) =>
        0.5 *
        (2 * p1[d] +
          (p2[d] - p0[d]) * t +
          (2 * p0[d] - 5 * p1[d] + 4 * p2[d] - p3[d]) * t * t +
          (3 * p1[d] - p0[d] - 3 * p2[d] + p3[d]) * t * t * t)
      out.push([along(0), along(1)])
    }
  }
  if (!closed) out.push(at(count - 1))
  return out
}

/**
 * One piece, and its mirror image across the body with `mirror`. Points are in body lengths: along
 * the body from the tail (0) to the head (1), and across it from the middle (0). An outline is a
 * `polygon` with straight sides, a `smooth` one through its points, or `half` of a smooth body from
 * tail to head; or the piece is an `ellipse` (middle, then radii) or a `line` with a `width`.
 */
function readPart(raw: unknown, at: string): ScenePart[] {
  const part = values(raw, at)
  const cut = flag(part.cut, `${at}.cut`)
  const mirror = flag(part.mirror, `${at}.mirror`)
  const tone = part.tone === undefined ? undefined : number(part.tone, `${at}.tone`, 0, 2)
  const kind = choice(
    Object.keys(part).find((key) => !['cut', 'mirror', 'tone', 'width'].includes(key)),
    at,
    ['polygon', 'smooth', 'half', 'ellipse', 'line']
  )
  const path = `${at}.${kind}`
  if (kind === 'ellipse') {
    const [s, n, along, across] = list(part.ellipse, path, 4, 4)
    const middle = number(n, path, -0.6, 0.6)
    const one = (side: 1 | -1): ScenePart => ({
      kind: 'ellipse',
      cut,
      tone,
      center: [number(s, path, -0.1, 1.1), side * middle],
      radius: [number(along, path, 0.004, 0.6), number(across, path, 0.004, 0.6)]
    })
    return mirror ? [one(1), one(-1)] : [one(1)]
  }
  const points = list(part[kind], path, 2, MOST.points).map((point, i): Point => {
    const [s, n] = list(point, `${path}[${i}]`, 2, 2)
    return [number(s, `${path}[${i}]`, -0.1, 1.1), number(n, `${path}[${i}]`, -0.6, 0.6)]
  })
  const sides = mirror ? [points, mirrored(points)] : [points]
  if (kind === 'line') {
    const width = number(part.width, `${at}.width`, 0.004, 0.6)
    return sides.map((line) => ({ kind, cut, tone, points: line, width }))
  }
  return sides.map((outline): ScenePart => {
    if (kind === 'polygon') return { kind, cut, tone, points: outline }
    if (kind === 'smooth') return { kind: 'polygon', cut, tone, points: smooth(outline, true) }
    const half = smooth(outline, false)
    return { kind: 'polygon', cut, tone, points: [...half, ...mirrored(half).reverse()] }
  })
}

function readCourse(raw: Values, at: string): SceneCourse {
  const kind = choice(raw.kind, `${at}.kind`, ['loop', 'pass', 'hover'])
  const drift = number(raw.drift, `${at}.drift`, 0, 0.2, 0)
  if (kind === 'loop')
    return {
      kind,
      center: pair(raw.center, `${at}.center`, -0.5, 1.5),
      radius: pair(raw.radius, `${at}.radius`, 0.01, 1),
      reverse: flag(raw.reverse, `${at}.reverse`)
    }
  if (kind === 'pass')
    return {
      kind,
      drift,
      y: number(raw.y, `${at}.y`, -0.2, 1.2),
      direction: raw.direction === -1 ? -1 : 1,
      slope: number(raw.slope, `${at}.slope`, -45, 45, 0),
      spin: number(raw.spin, `${at}.spin`, -720, 720, 0)
    }
  return {
    kind,
    drift,
    at: pair(raw.at, `${at}.at`, -0.5, 1.5),
    heading: number(raw.heading, `${at}.heading`, -360, 360, 0),
    sway: number(raw.sway, `${at}.sway`, 0, 90, 0)
  }
}

/** Reads a scene, or throws an error that names the first thing wrong in it. */
export function readScene(raw: unknown): Scene {
  const scene = values(raw, 'scene')
  const shapes = values(scene.shapes, 'shapes')
  const names = list(Object.keys(shapes), 'shapes', 1, MOST.shapes) as string[]
  const { name } = scene
  if (name !== undefined && (typeof name !== 'string' || !name.trim() || name.length > 40))
    fail('name', 'must be 1 to 40 characters')
  const drawn = names.map((shape) =>
    list(shapes[shape], `shapes.${shape}`, 1, MOST.parts).flatMap((part, i) => readPart(part, `shapes.${shape}[${i}]`))
  )
  const outline = drawn.flat().reduce((sum, part) => sum + (part.kind === 'ellipse' ? 1 : part.points.length), 0)
  if (outline > MOST.outline) fail('shapes', `have ${outline} outline points; the most is ${MOST.outline}`)
  return {
    name: name as string | undefined,
    field: choice(scene.field, 'field', sceneFields),
    shapes: drawn,
    cast: list(scene.cast, 'cast', 1, MOST.cast).map((entry, i): SceneFigure => {
      const at = `cast[${i}]`
      const figure = values(entry, at)
      const course = values(figure.course, `${at}.course`)
      return {
        shape: names.indexOf(choice(figure.shape, `${at}.shape`, names)),
        length: number(figure.length, `${at}.length`, 0.02, 1.5),
        ink: number(figure.ink, `${at}.ink`, 0, 1, 1),
        wiggle: number(figure.wiggle, `${at}.wiggle`, 0, 0.3, 0),
        flap: number(figure.flap, `${at}.flap`, 0, 0.8, 0),
        beat: number(figure.beat, `${at}.beat`, 0, 3, 0),
        soft: figure.soft === true,
        period: number(course.period, `${at}.course.period`, 10, 600),
        offset: number(course.offset, `${at}.course.offset`, 0, 1, 0),
        course: readCourse(course, `${at}.course`)
      }
    }),
    moments: list(scene.moments, 'moments', 1, MOST.moments).map((time, i) => number(time, `moments[${i}]`, 0, 10_000))
  }
}

/** Reads a scene file's text, or throws an error that names the first thing wrong in it. */
export function readSceneFile(text: string): Scene {
  let raw: unknown
  try {
    raw = JSON.parse(text)
  } catch (error) {
    throw new Error(`is not valid JSON (${error instanceof Error ? error.message : 'unreadable'})`, { cause: error })
  }
  return readScene(raw)
}
