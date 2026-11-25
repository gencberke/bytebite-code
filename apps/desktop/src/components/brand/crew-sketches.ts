// Design (pending, GEN-270): three of the crew drawn by hand in characters, in the line of
// ByteBite's faces (bytebite-faces.ts), to judge against the converted crew in bytebite-ascii.ts.

const puff = String.raw`
        \     |     /
     .-""""""""""""""-.
 '. /                  \ .'
   |   (@)        (@)   |
 --|                    |--
   |        \__/        |
 .' \                  / '.
     '-.____________.-'
        /     |     \
`

const manta = String.raw`
             _                _
            ( \              / )
             \ '.__________.' /
  __..--"""""'  (@)      (@)  '"""""--..__
 '-..__             \__/             __..-'
       ""--..__                __..--""
               ""--..____..--""
                      ||
                      ||
                      '
`

const kali = String.raw`
        .-""""""""""""-.
      .'                '.
     /                    \
    |    (@)        (@)    |
    |          __          |
     \        \__/        /
      '.                .'
    .-. '-.__      __.-' .-.
   (   \    / |  | \    /   )
    '.  '--'  |  |  '--'  .'
      '-.__.-'    '-.__.-'
`

const trimmed = (drawing: string) => drawing.replace(/^\n|\n$/g, '')

/** Puff, Manta and Kali from the front, as text for `AsciiDrawing`. */
export const crewSketches = { puff: trimmed(puff), manta: trimmed(manta), kali: trimmed(kali) }
