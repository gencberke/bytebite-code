// What a scene shows at one moment, in the form the renderer draws: where every figure of a scene file
// stands, or the cells a painted scene has filled.
import { CellCanvas } from './cell-canvas'
import type { PaintedScene } from './painted-scene'
import { figureBuffer, placeFigures } from './scene-cast'
import type { Scene } from './scene-definition'

export type AnyScene = Scene | PaintedScene
export type ScenePicture = Float32Array | CellCanvas
/** Quiet zone in units of scene height, as in the scene file shader. `kept` is the share of ink left inside it. */
export type QuietZone = { x: number; y: number; width: number; height: number; kept: number }
export type SceneGrid = { cols: number; rows: number; aspect: number; calm?: QuietZone }

/** Compute the same soft edge as the shader, only when the layout changes.
 * The center keeps only `kept` of its ink, and the outer cells need no work at all. */
function fadeInk({ cols, rows, aspect, calm }: SceneGrid) {
  if (!calm) return undefined
  const offsets: number[] = []
  const shares: number[] = []
  const first = Math.max(0, Math.floor(((calm.x - calm.width * 1.35) * cols) / aspect))
  const end = Math.min(cols, Math.ceil(((calm.x + calm.width * 1.35) * cols) / aspect))
  for (let y = 0; y < rows; y++) {
    const down = ((rows - y - 0.5) / rows - calm.y) / calm.height
    if (Math.abs(down) >= 1.35) continue
    const vertical = down * down * down * down
    for (let x = first; x < end; x++) {
      const across = (((x + 0.5) * aspect) / cols - calm.x) / calm.width
      const distance = vertical + across * across * across * across
      if (distance >= 1.35 ** 4) continue
      const edge = distance <= 0.9 ** 4 ? 0 : (Math.sqrt(Math.sqrt(distance)) - 0.9) / 0.45
      offsets.push((y * cols + x) * 4 + 1)
      shares.push(calm.kept + (1 - calm.kept) * edge * edge * (3 - 2 * edge))
    }
  }
  return (pixels: Uint8Array) => {
    for (let i = 0; i < offsets.length; i++) pixels[offsets[i]!]! *= shares[i]!
  }
}

export const isPainted = (scene: AnyScene): scene is PaintedScene => 'layOut' in scene

/** Draws moments of the scene into one buffer, which the next moment reuses. */
export function pictureOf(scene: AnyScene): (time: number, grid: SceneGrid) => ScenePicture {
  if (!isPainted(scene)) {
    const figures = figureBuffer(scene.cast)
    return (time, { aspect }) => placeFigures(scene.cast, time, aspect, figures)
  }
  let cells = new CellCanvas(0, 0)
  let paint: ReturnType<PaintedScene['layOut']> | undefined
  let quiet: QuietZone | undefined
  let fade: ReturnType<typeof fadeInk>
  return (time, grid) => {
    const { cols, rows, calm } = grid
    const resize = cells.cols !== cols || cells.rows !== rows
    if (resize || quiet !== calm) {
      quiet = calm
      fade = fadeInk(grid)
    }
    if (!paint || resize) {
      cells = new CellCanvas(cols, rows)
      paint = scene.layOut(cols, rows)
    }
    // Paint starts from fresh ground. Fade just once before either edge
    // reads the picture, without a second full copy for each canvas.
    paint(cells, time)
    fade?.(cells.pixels)
    return cells
  }
}
