// Where each of a scene's figures is at a given time. The scene is as tall as 1 and `aspect` wide; y
// grows downward. A heading is the direction a figure faces, in radians from the x axis toward y.
import type { SceneFigure } from './scene-definition'

/** Floats for each figure in the buffer `placeFigures` fills, as the renderer reads them. */
const FIGURE_FLOATS = 12

/** A buffer for every figure, to fill once a frame. */
export const figureBuffer = (cast: SceneFigure[]) => new Float32Array(cast.length * FIGURE_FLOATS)

/**
 * How much of the bow a body on a turn would take that the drawing shows. A long body following a
 * tight loop exactly reads as a banana; a share of it reads as turning.
 */
const BOW = 0.55

const RADIANS = Math.PI / 180

/**
 * Writes where every figure is `time` seconds into the scene, for a scene `aspect` times as wide
 * as tall, into `out`: x, y, the heading's cosine and sine; length, shape, ink and bend; the tail's
 * swing, where in its beat it is, in radians, how wide its wings are open and whether it is soft. Nothing is
 * allocated, so a moving scene makes no garbage.
 */
export function placeFigures(cast: SceneFigure[], time: number, aspect: number, out: Float32Array): Float32Array {
  for (let index = 0; index < cast.length; index++) {
    const figure = cast[index]!
    const { course } = figure
    const turn = time / figure.period + figure.offset
    const angle = 2 * Math.PI * turn
    let x: number
    let y: number
    let heading: number
    let bend = 0
    if (course.kind === 'pass') {
      // It leaves one side by a body length before it enters the other.
      const span = aspect + 2 * figure.length
      const along = (turn - Math.floor(turn)) * span - figure.length
      const slope = course.slope * RADIANS
      x = course.direction === 1 ? along : aspect - along
      y = course.y + course.drift * Math.sin(angle * 3) + Math.tan(slope) * (along - aspect / 2)
      heading = (course.direction === 1 ? slope : Math.PI - slope) + course.spin * RADIANS * turn
    } else if (course.kind === 'hover') {
      x = course.at[0] * aspect + course.drift * Math.cos(angle)
      y = course.at[1] + 0.6 * course.drift * Math.sin(2 * angle)
      heading = (course.heading + course.sway * Math.sin(angle)) * RADIANS
    } else {
      const way = course.reverse ? -1 : 1
      const radiusX = course.radius[0] * aspect
      const radiusY = course.radius[1]
      const sin = Math.sin(way * angle)
      const cos = Math.cos(angle)
      x = course.center[0] * aspect + radiusX * cos
      y = course.center[1] + radiusY * sin
      heading = Math.atan2(way * radiusY * cos, -way * radiusX * sin)
      // The loop's curvature where the figure is; a body of length L on a turn of radius R bows
      // by L / 2R at its ends, in body lengths. Wings do not bow.
      if (!figure.flap) {
        const curvature = (radiusX * radiusY) / ((radiusX * sin) ** 2 + (radiusY * cos) ** 2) ** 1.5
        bend = way * Math.min(BOW * 0.5 * figure.length * curvature, 0.4)
      }
    }
    const beat = 2 * Math.PI * figure.beat * time
    const at = index * FIGURE_FLOATS
    out[at] = x
    out[at + 1] = y
    out[at + 2] = Math.cos(heading)
    out[at + 3] = Math.sin(heading)
    out[at + 4] = figure.length
    out[at + 5] = figure.shape
    out[at + 6] = figure.ink
    out[at + 7] = bend
    out[at + 8] = figure.wiggle
    out[at + 9] = beat
    out[at + 10] = 1 - figure.flap * (0.5 + 0.5 * Math.sin(beat))
    out[at + 11] = figure.soft ? 1 : 0
  }
  return out
}
