// Design (prototype, GEN-271, GEN-272): who swims in the ocean scene and where each is at a given
// time. The scene is as tall as 1 and `aspect` wide; y grows downward. A heading is the direction a
// swimmer faces, in radians from the x axis toward y.
import { oceanSprites } from './ocean-sprites'

type Course =
  /** Round an ellipse whose center and radii are in shares of the scene's width and height. */
  | { kind: 'loop'; center: [number, number]; radius: [number, number]; period: number; offset: number }
  /** Straight across at height `y`, rising and falling by `drift`, entering again after it leaves. */
  | { kind: 'pass'; y: number; drift: number; period: number; offset: number; direction: 1 | -1 }

type Member = {
  sprite: number
  /** Body length in scene heights. */
  length: number
  /** How strongly it is inked, from 0 to 1: a swimmer far below is fainter. */
  ink: number
  /** How far the tail swings, in body lengths, and tail beats a second. */
  wiggle: number
  beat: number
  course: Course
}

const { hammerhead, manta, turtle, fish } = oceanSprites.place

const school: Member[] = [0, 1, 2, 3, 4].map((i) => ({
  sprite: fish,
  length: 0.05,
  ink: 0.4,
  wiggle: 0.1,
  beat: 1.6,
  course: {
    kind: 'pass',
    y: 0.07 + 0.025 * ((i * 3) % 5),
    drift: 0.01,
    period: 70,
    offset: 0.3 + 0.016 * i,
    direction: 1
  }
}))

/**
 * The cast from the deepest to the nearest: a later swimmer passes over an earlier one. Behind New
 * session the middle of the scene is quiet under the greeting and the composer, so the courses
 * keep to the open water above and below it: ByteBite circles where the drawing used to be, the
 * manta and the school cross above, the turtle and the second hammerhead below.
 */
const cast: Member[] = [
  {
    sprite: manta,
    length: 0.19,
    ink: 0.35,
    wiggle: 0,
    beat: 0,
    course: { kind: 'pass', y: 0.2, drift: 0.03, period: 130, offset: 0.2, direction: -1 }
  },
  {
    sprite: turtle,
    length: 0.12,
    ink: 0.3,
    wiggle: 0,
    beat: 0,
    course: { kind: 'pass', y: 0.93, drift: 0.015, period: 170, offset: 0.55, direction: 1 }
  },
  ...school,
  {
    sprite: hammerhead,
    length: 0.2,
    ink: 0.5,
    wiggle: 0.05,
    beat: 0.45,
    course: { kind: 'loop', center: [0.22, 0.78], radius: [0.16, 0.2], period: 95, offset: 0.4 }
  },
  // ByteBite, nearest and fully inked.
  {
    sprite: hammerhead,
    length: 0.34,
    ink: 1,
    wiggle: 0.04,
    beat: 0.3,
    course: { kind: 'loop', center: [0.6, 0.27], radius: [0.24, 0.16], period: 80, offset: 0.62 }
  }
]

/**
 * Composed moments, in seconds of scene time, for a window about as wide as New session's default:
 * ByteBite whole and clear of the quiet zone, heading a different way in each; the manta, the
 * school and the turtle whole in view and nothing within reach of another. A still scene shows
 * one; moving starts from it.
 */
export const OCEAN_MOMENTS = [1372.5, 1034.5, 1467, 720.5] as const

/** The largest number of swimmers the scene is ever asked to draw. */
export const SWIMMER_COUNT = cast.length
/** Floats for each swimmer in the buffer `placeSwimmers` fills, as the renderer reads them. */
export const SWIMMER_FLOATS = 12

/** A buffer for every swimmer, to fill once a frame. */
export const swimmerBuffer = () => new Float32Array(SWIMMER_COUNT * SWIMMER_FLOATS)

/**
 * How much of the bow a body on a turn would take that the drawing shows. A long body following a
 * tight loop exactly reads as a banana; a share of it reads as turning.
 */
const BOW = 0.55

/**
 * Writes where every swimmer is `time` seconds into the scene, for a scene `aspect` times as wide
 * as tall, into `out`: x, y, the heading's cosine and sine; length, sprite, ink and bend; the tail's
 * swing and where in its beat it is, in radians. Nothing is allocated, so a moving scene makes no
 * garbage.
 */
export function placeSwimmers(time: number, aspect: number, out: Float32Array): Float32Array {
  for (let index = 0; index < cast.length; index++) {
    const member = cast[index]!
    const { course } = member
    const turn = time / course.period + course.offset
    let x: number
    let y: number
    let heading: number
    let bend = 0
    if (course.kind === 'pass') {
      // It leaves one side by a body length before it enters the other.
      const span = aspect + 2 * member.length
      const along = (turn - Math.floor(turn)) * span - member.length
      x = course.direction === 1 ? along : aspect - along
      y = course.y + course.drift * Math.sin(2 * Math.PI * turn * 3)
      heading = course.direction === 1 ? 0 : Math.PI
    } else {
      const angle = 2 * Math.PI * turn
      const radiusX = course.radius[0] * aspect
      const radiusY = course.radius[1]
      const sin = Math.sin(angle)
      const cos = Math.cos(angle)
      x = course.center[0] * aspect + radiusX * cos
      y = course.center[1] + radiusY * sin
      heading = Math.atan2(radiusY * cos, -radiusX * sin)
      // The loop's curvature where the swimmer is; a body of length L on a turn of radius R bows
      // by L / 2R at its ends, in body lengths.
      const curvature = (radiusX * radiusY) / ((radiusX * sin) ** 2 + (radiusY * cos) ** 2) ** 1.5
      bend = Math.min(BOW * 0.5 * member.length * curvature, 0.4)
    }
    const at = index * SWIMMER_FLOATS
    out[at] = x
    out[at + 1] = y
    out[at + 2] = Math.cos(heading)
    out[at + 3] = Math.sin(heading)
    out[at + 4] = member.length
    out[at + 5] = member.sprite
    out[at + 6] = member.ink
    out[at + 7] = bend
    out[at + 8] = member.wiggle
    out[at + 9] = 2 * Math.PI * member.beat * time
  }
  return out
}
