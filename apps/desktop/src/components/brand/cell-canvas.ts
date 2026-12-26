// A grid of character cells to paint on, like pixel art: a "pixel" is two columns by one row, which
// is square. A painted scene draws on it and the scene renderer shows it.

/** Bytes for each cell: its character counted from the space, its ink, and its tone. */
const BYTES = 4

/** The characters a cell can hold, in the order `pixels` counts them. */
export const CELL_CHARACTERS = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)).join('')

/** In a sprite: covers what is behind it with nothing. A space leaves what is behind it. */
const COVER = '$'

const MIRROR: Record<string, string> = {
  '/': '\\',
  '\\': '/',
  '(': ')',
  ')': '(',
  '<': '>',
  '>': '<',
  '[': ']',
  ']': '[',
  '{': '}',
  '}': '{',
  '`': "'",
  "'": '`'
}

/** Rows of characters, drawn facing right. */
export type Sprite = readonly string[]

export const widthOf = (sprite: Sprite) => Math.max(...sprite.map((line) => line.length))

/** One row of a sprite, ready to paint: the cells from the first to the last character. */
type SpriteRow = { from: number; codes: Uint8Array }

/** In `codes`, what a space in a sprite is: the cell keeps what is behind it. */
const KEEP = 255

type ReadySprite = { wide: number; rows: SpriteRow[] }

const ready = [new WeakMap<Sprite, ReadySprite>(), new WeakMap<Sprite, ReadySprite>()] as const

/** The sprite as cell values, worked out once for each way it faces: most are painted every frame. */
function readySprite(sprite: Sprite, flip: boolean): ReadySprite {
  const known = ready[flip ? 1 : 0].get(sprite)
  if (known) return known
  const wide = widthOf(sprite)
  const rows = sprite.map((line) => {
    const characters = [...line.padEnd(wide)]
    if (flip) characters.reverse()
    const shown = characters.map((character) => (flip ? (MIRROR[character] ?? character) : character)).join('')
    const from = Math.max(0, shown.search(/\S/))
    const codes = Uint8Array.from(shown.trimEnd().slice(from), (_, i) => codeOf(shown.charAt(from + i)))
    return { from, codes }
  })
  const made = { wide, rows }
  ready[flip ? 1 : 0].set(sprite, made)
  return made
}

const codeOf = (character: string) =>
  character === ' ' ? KEEP : character === COVER ? 0 : character.charCodeAt(0) - 32

/** The pen stroke of a shadow. */
const STROKE = codeOf('/')

export type StampOptions = {
  ink?: number
  tone?: number
  /** Face left. */
  flip?: boolean
  /** Rows below this one stay hidden, as for a rider going under the sand. */
  ground?: number
  /** Keep a clear edge around each row, so shaded ground never runs into the figure. */
  clear?: boolean
}

export class CellCanvas {
  readonly cols: number
  readonly rows: number
  /** Four bytes a cell, the bottom row first, as WebGL reads a texture. */
  readonly pixels: Uint8Array<ArrayBuffer>
  /** How near the ground drawn in each cell is; what is painted further away stays behind it. */
  readonly near: Uint8Array
  /** The depth being painted: a cell whose ground is nearer keeps it. */
  depth = 0

  constructor(cols: number, rows: number) {
    this.cols = cols
    this.rows = rows
    this.pixels = new Uint8Array(cols * rows * BYTES)
    this.near = new Uint8Array(cols * rows)
  }

  /** Starts from a finished ground of the same size, whose nearness decides what it hides. */
  startFrom(ground: CellCanvas) {
    this.pixels.set(ground.pixels)
    this.near.set(ground.near)
  }

  /** `ink` is how strongly the character shows; `tone` goes from the field's color (0) to the figures' (1). */
  put(x: number, y: number, character: string, ink = 1, tone = 1) {
    this.set(Math.round(x), Math.round(y), codeOf(character), Math.max(0, Math.min(255, ink * 255)), tone * 255)
  }

  /** Sets one cell, unless it is off the canvas or behind nearer ground. */
  private set(x: number, y: number, code: number, ink: number, tone: number) {
    if (code === KEEP || x < 0 || y < 0 || x >= this.cols || y >= this.rows) return
    const cell = (this.rows - 1 - y) * this.cols + x
    if (this.near[cell]! > this.depth) return
    const at = cell * BYTES
    this.pixels[at] = code
    this.pixels[at + 1] = ink
    this.pixels[at + 2] = tone
  }

  /** Paints ground: like `put`, and it hides whatever is painted further away later on. */
  lay(x: number, y: number, character: string, ink = 1, tone = 1) {
    x = Math.round(x)
    y = Math.round(y)
    if (x < 0 || y < 0 || x >= this.cols || y >= this.rows) return
    this.put(x, y, character, ink, tone)
    this.near[(this.rows - 1 - y) * this.cols + x] = this.depth
  }

  /**
   * Lays shadow on a stretch of one row: what is there pales and pen strokes fill the gaps, which reads
   * as shade in a light theme and in a dark one.
   */
  shade(y: number, from: number, to: number) {
    const last = Math.min(this.cols - 1, Math.round(to))
    for (let x = Math.max(0, Math.round(from)); x <= last; x++) {
      const at = ((this.rows - 1 - y) * this.cols + x) * BYTES
      const edge = x - from < 2 || to - x < 2
      const ink = this.pixels[at + 1]! * 0.45
      this.pixels[at + 1] = ink
      if (!edge && ((ink > 30 && this.pixels[at] !== 0) || (x + y) % 2)) continue
      this.pixels[at] = STROKE
      this.pixels[at + 1] = (edge ? 0.6 : 0.3) * 255
      this.pixels[at + 2] = 0.3 * 255
    }
  }

  /** Paints a sprite with its feet on row `y` and its middle on column `x`. */
  stamp(sprite: Sprite, x: number, y: number, options: StampOptions = {}) {
    const { ink = 1, tone = 1, flip = false, ground = Infinity, clear = false } = options
    const { wide, rows } = readySprite(sprite, flip)
    const left = Math.round(x - wide / 2)
    const top = Math.round(y) - rows.length + 1
    const [inkByte, toneByte] = [Math.max(0, Math.min(255, ink * 255)), tone * 255]
    for (let r = 0; r < rows.length && top + r <= ground; r++) {
      const { from, codes } = rows[r]!
      if (!codes.length) continue
      const start = left + from
      if (clear) for (let c = -1; c <= codes.length; c++) this.set(start + c, top + r, 0, 255, 255)
      for (let c = 0; c < codes.length; c++) this.set(start + c, top + r, codes[c]!, inkByte, toneByte)
    }
  }
}
