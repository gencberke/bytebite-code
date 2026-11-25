// Design (prototype, GEN-271): who swims in the ocean scene and where each is at a given time.
import { oceanSprites } from './ocean-sprites'

/**
 * One swimmer at one moment. The scene is as tall as 1 and `aspect` wide; y grows downward.
 * `heading` is the direction it faces, in radians from the x axis toward y.
 */
export type Swimmer = {
  sprite: number
  x: number
  y: number
  heading: number
  /** Body length in scene heights. */
  length: number
  /** How strongly it is inked, from 0 to 1: a swimmer far below is fainter. */
  ink: number
  /** How far the tail swings, in body lengths, and where in its beat it is, in radians. */
  wiggle: number
  phase: number
  /** How much the body bows along its turn, in body lengths. */
  bend: number
}

type Course =
  /** Round an ellipse whose center and radii are in shares of the scene's width and height. */
  | { kind: 'loop'; center: [number, number]; radius: [number, number]; period: number; offset: number }
  /** Straight across at height `y`, rising and falling by `drift`, entering again after it leaves. */
  | { kind: 'pass'; y: number; drift: number; period: number; offset: number; direction: 1 | -1 }

type Member = {
  sprite: number
  length: number
  ink: number
  wiggle: number
  /** Tail beats per second. */
  beat: number
  course: Course
}

const { hammerhead, manta, turtle, fish } = oceanSprites.place

const school: Member[] = [0, 1, 2, 3, 4].map((i) => ({
  sprite: fish,
  length: 0.035,
  ink: 0.42,
  wiggle: 0.1,
  beat: 1.6,
  course: {
    kind: 'pass',
    y: 0.34 + 0.035 * ((i * 3) % 5),
    drift: 0.015,
    period: 70,
    offset: 0.3 + 0.012 * i,
    direction: 1
  }
}))

/** The cast from the deepest to the nearest: a later swimmer passes over an earlier one. */
const cast: Member[] = [
  {
    sprite: turtle,
    length: 0.1,
    ink: 0.28,
    wiggle: 0,
    beat: 0,
    course: { kind: 'pass', y: 0.2, drift: 0.02, period: 170, offset: 0.55, direction: 1 }
  },
  {
    sprite: manta,
    length: 0.17,
    ink: 0.34,
    wiggle: 0,
    beat: 0,
    course: { kind: 'pass', y: 0.66, drift: 0.04, period: 130, offset: 0.2, direction: -1 }
  },
  ...school,
  {
    sprite: hammerhead,
    length: 0.2,
    ink: 0.5,
    wiggle: 0.05,
    beat: 0.45,
    course: { kind: 'loop', center: [0.3, 0.6], radius: [0.2, 0.26], period: 95, offset: 0.4 }
  },
  {
    sprite: hammerhead,
    length: 0.36,
    ink: 1,
    wiggle: 0.04,
    beat: 0.3,
    course: { kind: 'loop', center: [0.68, 0.46], radius: [0.22, 0.32], period: 80, offset: 0.62 }
  }
]

/** The largest number of swimmers the scene is ever asked to draw. */
export const SWIMMER_COUNT = cast.length

/** Where every swimmer is `time` seconds into the scene, for a scene `aspect` times as wide as tall. */
export function swimmersAt(time: number, aspect: number): Swimmer[] {
  return cast.map((member) => {
    const { course } = member
    const turn = time / course.period + course.offset
    const base = {
      sprite: member.sprite,
      length: member.length,
      ink: member.ink,
      wiggle: member.wiggle,
      phase: 2 * Math.PI * member.beat * time
    }
    if (course.kind === 'pass') {
      // It leaves one side by a body length before it enters the other.
      const span = aspect + 2 * member.length
      const along = (turn - Math.floor(turn)) * span - member.length
      return {
        ...base,
        x: course.direction === 1 ? along : aspect - along,
        y: course.y + course.drift * Math.sin(2 * Math.PI * turn * 3),
        heading: course.direction === 1 ? 0 : Math.PI,
        bend: 0
      }
    }
    const angle = 2 * Math.PI * turn
    const radiusX = course.radius[0] * aspect
    const radiusY = course.radius[1]
    return {
      ...base,
      x: course.center[0] * aspect + radiusX * Math.cos(angle),
      y: course.center[1] + radiusY * Math.sin(angle),
      heading: Math.atan2(radiusY * Math.cos(angle), -radiusX * Math.sin(angle)),
      // The body bows the way it turns: more for a long body on a tight loop.
      bend: Math.min((0.5 * member.length) / Math.min(radiusX, radiusY), 0.6)
    }
  })
}
