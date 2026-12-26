import type { CellCanvas } from './cell-canvas'

/**
 * A scene the app paints itself, one character cell at a time, for worlds of small figures and events
 * that a scene file's field and cast cannot describe. Scene files stay data (D-98).
 */
export type PaintedScene = {
  /** The font size of its characters, in CSS pixels. */
  characters: number
  /** Its ink next to the other scenes', whose characters are larger and heavier. */
  ink: number
  /** Composed moments in seconds of scene time; a visit starts from one of them. */
  moments: number[]
  /** Lays the scene out for a grid, then paints any moment of it. */
  layOut(cols: number, rows: number): (cells: CellCanvas, time: number) => void
}
