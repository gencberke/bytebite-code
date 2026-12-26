// What a scene shows at one moment, in the form the renderer draws: where every figure of a scene file
// stands, or the cells a painted scene has filled.
import { CellCanvas } from './cell-canvas'
import type { PaintedScene } from './painted-scene'
import { figureBuffer, placeFigures } from './scene-cast'
import type { Scene } from './scene-definition'

export type AnyScene = Scene | PaintedScene
export type ScenePicture = Float32Array | CellCanvas
export type SceneGrid = { cols: number; rows: number; aspect: number }

export const isPainted = (scene: AnyScene): scene is PaintedScene => 'layOut' in scene

/** Draws moments of the scene into one buffer, which the next moment reuses. */
export function pictureOf(scene: AnyScene): (time: number, grid: SceneGrid) => ScenePicture {
  if (!isPainted(scene)) {
    const figures = figureBuffer(scene.cast)
    return (time, { aspect }) => placeFigures(scene.cast, time, aspect, figures)
  }
  let cells = new CellCanvas(0, 0)
  let paint: ReturnType<PaintedScene['layOut']> | undefined
  return (time, { cols, rows }) => {
    if (!paint || cells.cols !== cols || cells.rows !== rows) {
      cells = new CellCanvas(cols, rows)
      paint = scene.layOut(cols, rows)
    }
    paint(cells, time)
    return cells
  }
}
