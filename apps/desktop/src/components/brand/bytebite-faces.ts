// Design (pending, GEN-270): ByteBite's face in characters, one per expression.
//
// The faces are composed by hand, not converted from a picture: one head, and for each expression
// a pair of eyes, a mouth and at most a mark above the head. A face this small is a few
// characters, so each one is chosen.

/** The head from the front: the hammer with an eye lobe at each end, and the neck below it. */
const head = [
  '    .-""""""-.                .-""""""-.    ',
  "  .'          '-.__________.-'          '.  ",
  ' /                                        \\ ',
  '|                                          |',
  '|                                          |',
  ' \\                                        / ',
  "  '-.______                      ______.-'  ",
  "           '-.                .-'           ",
  '              \\              /              ',
  '               \\            /               ',
  '                |          |                '
]

/** Where the parts sit in the head: the eyes fill three rows of each lobe, the mouth two rows. */
const EYE = { row: 2, left: 5, right: 32, width: 7, height: 3 }
const MOUTH = { row: 4, col: 17, width: 10, height: 2 }

type Face = {
  /** The left eye; the right eye is the same unless `rightEye` is given. */
  eye: string[]
  rightEye?: string[]
  mouth: string[]
  /** Rows drawn above the head: a question mark, a `z`. */
  mark?: string[]
}

const faces = {
  neutral: {
    eye: ['   _   ', '  (@)  ', '       '],
    mouth: ['          ', '   \\__/   ']
  },
  happy: {
    eye: ['       ', '  .-.  ', " '   ' "],
    mouth: [' .______. ', '  \\____/  ']
  },
  focused: {
    eye: ['       ', ' _____ ', '  (@)  '],
    mouth: ['          ', '   ----   ']
  },
  thinking: {
    eye: ['    _  ', '   (@) ', '       '],
    mouth: ['          ', '    ~~    '],
    mark: [
      '                                    ?',
      '                                  o',
      '                                .'
    ]
  },
  needsYou: {
    eye: ['  .-.  ', ' ( @ ) ', "  '-'  "],
    mouth: ['          ', '   \\__/   '],
    mark: ['                     |', '                     |', '                     o']
  },
  surprised: {
    eye: ['  .-.  ', ' ( o ) ', "  '-'  "],
    mouth: ['    __    ', '   (__)   '],
    mark: ['                \\    |    /', '                 \\   |   /']
  },
  oops: {
    eye: ['       ', '  \\    ', '   >   '],
    rightEye: ['       ', '    /  ', '   <   '],
    mouth: ['          ', '  /\\/\\/\\  '],
    mark: [
      '                                      .',
      '                                     / \\',
      '                                     \\_/'
    ]
  },
  tired: {
    eye: ['       ', ' _____ ', '  \\@/  '],
    mouth: ['    __    ', '   (__)   '],
    mark: ['                                    z']
  },
  asleep: {
    eye: ['       ', '       ', '  \\_/  '],
    mouth: ['          ', '    --    '],
    mark: [
      '                                      Z',
      '                                   z',
      '                                z'
    ]
  }
} satisfies Record<string, Face>

export type ByteBiteExpression = keyof typeof faces

function place(rows: string[], part: string[], row: number, col: number, size: { width: number; height: number }) {
  if (part.length !== size.height || part.some((line) => line.length !== size.width))
    throw new Error(`a face part must be ${size.width} by ${size.height} characters`)
  part.forEach((line, i) => {
    const target = rows[row + i] ?? ''
    rows[row + i] = target.slice(0, col) + line + target.slice(col + line.length)
  })
}

function compose(face: Face): string {
  const rows = [...head]
  place(rows, face.eye, EYE.row, EYE.left, EYE)
  place(rows, face.rightEye ?? face.eye, EYE.row, EYE.right, EYE)
  place(rows, face.mouth, MOUTH.row, MOUTH.col, MOUTH)
  return [...(face.mark ?? []), ...rows].map((line) => line.trimEnd()).join('\n')
}

const expressions = Object.keys(faces) as ByteBiteExpression[]

/** ByteBite's face for each expression, as text for `AsciiDrawing`. */
export const bytebiteFaces = Object.fromEntries(
  expressions.map((expression) => [expression, compose(faces[expression])])
) as Record<ByteBiteExpression, string>
