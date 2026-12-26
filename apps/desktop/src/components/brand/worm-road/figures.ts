// Everyone and everything small in Worm Road, drawn by hand, facing right.
import type { CellCanvas, Sprite } from '../cell-canvas'
import { widthOf } from '../cell-canvas'
import { wrap } from './curves'

const art = (text: string): Sprite => text.replace(/^\n/, '').split('\n')

export const PUFF: readonly Sprite[] = [['.o.'], [' .. ', '(  )'], [' .-. ', '(   )'], [' .  . ']]

// Head wraps after real desert dress: a plain wrap, one with a rolled
// blanket over the shoulder, a peaked hood.
const WRAPS: readonly Sprite[] = [['  .-.  '], ["'.-=.  "], ['  /^.  ']]

// The herders keep worms and goats and grow melons. They go covered against the sand: only the eyes
// show, a scarf trails behind, a sash holds the robe. `#` is each one's own cloth.
const POSES = {
  walk: [
    [' ~(")  ', ' /#=#\\ ', ' /###) ', '  / \\  '],
    ['~-(")  ', ' /#=#\\ ', '~(###\\ ', '  |\\   '],
    ['-~(")  ', ' (#=#\\ ', ' /###\\ ', '  ||   '],
    ['~~(")  ', ' /#=#) ', '~/###| ', '  /|   ']
  ],
  stand: [
    [' ~(")  ', ' /#=#\\ ', ' /###\\ ', '  | |  '],
    [' -(")  ', ' /#=#\\ ', ' (###\\ ', '  | |  ']
  ],
  sit: [['  (")  ', ' /#=#\\ ', '(_##>_)']],
  play: [
    ['  (")  ', ' /#}==o', '(_##>_)'],
    ['  (") \'', ' /#}=-o', '(_##>_)']
  ],
  wave: [
    [' ~(") /', ' /#=#/ ', ' /###\\ ', '  | |  '],
    [' -(")  ', ' /#=#--', ' /###\\ ', '  | |  ']
  ],
  carry: [
    [' \\(")/ ', '  #=#  ', ' /###\\ ', '  / \\  '],
    [' \\(")/ ', '  #=#  ', ' (###\\ ', '  |\\   ']
  ],
  sweep: [
    [' ~(")  ', ' /#=#\\ ', ' /### \\', '  | | w'],
    [' -(")  ', ' /#=#\\ ', ' /### |', '  | |w ']
  ],
  // Shooing with a long crook.
  swing: [
    [' ~(")  ?', ' /#=#\\_|', '~/###\\ |', '  / \\   '],
    ['~-(")   ', ' /#=#\\_?', ' (###\\/ ', '  / >   '],
    ['~~(")   ', ' /#=#\\--?', '~(###\\  ', '  /  >  '],
    [' ~(")   ', ' /#=#\\_ ', ' /###\\ \\', '  < \\   ?']
  ],
  cheer: [
    ['\\~(") /', ' \\#=#/ ', ' /###\\ ', '  / \\  '],
    [' ~(") ?', '-(#=#)|', ' /###\\ ', '  | |  ']
  ],
  // Away, whatever it is.
  flee: [
    ['\\~(") /', ' \\#=#/ ', '~/###\\ ', '  / >  '],
    ['~\\(")/ ', ' \\#=#/ ', ' (###\\~', '  >\\   ']
  ],
  // Low to the sand: bent double and quick, or flat on the belly.
  sneak: [
    ['      .-. ', ' ~_.-=(") ', ' /###=/-, ', '~/_/ /_   '],
    ['      .-. ', '~-_.-=(") ', ' (###=/-  ', '~ \\_\\ \\_  ']
  ],
  crawl: [
    ['        .-. ', '_..-##==(")-', "~'-_/_/-'   "],
    ['        .-. ', '_..-##==(")_', " ~'\\_\\_-'-' "],
    ['       .-.  ', '_.--##=(")_-', " ~'_/-_/'   "]
  ]
} satisfies Record<string, Sprite[]>

export type Pose = keyof typeof POSES

const RATE: Record<Pose, number> = {
  walk: 5,
  carry: 5,
  swing: 5,
  flee: 9,
  sneak: 4,
  crawl: 4,
  stand: 2,
  sit: 2,
  play: 2,
  wave: 2,
  sweep: 2,
  cheer: 2
}

const dressed = ['#', '%', ':'].map(
  (cloth) =>
    Object.fromEntries(
      Object.entries(POSES).map(([pose, frames]) => [
        pose,
        frames.map((frame) => frame.map((line) => line.replaceAll('#', cloth)))
      ])
    ) as unknown as Record<Pose, Sprite[]>
)

export type Look = {
  /** Which way they face. */
  dir?: number
  /** Which wrap and cloth, by number. */
  who?: number
  ink?: number
  tone?: number
  /** On the head, with both hands. */
  carry?: Sprite
  gear?: 'lantern' | 'crook' | 'basket'
}

const GEAR: Record<'lantern' | 'crook', Sprite> = {
  lantern: ['(o)', ' | ', ' | ', ' | ', ' | '],
  crook: [' ? ', ' | ', ' | ', ' | ', ' | ', ' | ']
}
const BASKET: Sprite = ['(%', '(%', "'-"]
export const POT: Sprite = ['(~)', '(_)']
export const MELONS: Sprite = ['(%%%)']

/** One of the herders with their feet on row `y`. Low poses bring their own head. */
export function drawFolk(cells: CellCanvas, x: number, y: number, pose: Pose, time: number, look: Look = {}) {
  const { dir = 1, who = 0, ink = 1, tone = 1, carry, gear } = look
  const frames = dressed[who % 3]![pose]
  const body = frames[wrap(Math.floor(time * RATE[pose]), frames.length)]!
  const options = { flip: dir < 0, ink, tone, clear: true }
  if (pose === 'sneak' || pose === 'crawl') return cells.stamp(body, x, y, options)
  const feet = y - (pose === 'cheer' && Math.floor(time * 2.5) % 2 === 0 ? 1 : 0)
  if (gear === 'basket') cells.stamp(BASKET, x - 4 * dir, y - 1, options)
  cells.stamp(body, x + ((widthOf(body) - 7) / 2) * dir, feet, options)
  cells.stamp(WRAPS[who % 3]!, x, feet - body.length, options)
  if (gear === 'lantern' || gear === 'crook') cells.stamp(GEAR[gear], x + 5 * dir, y, { ink, tone })
  if (carry) cells.stamp(carry, x, feet - body.length - 1, { ink, tone, clear: true })
}

// Standing low on the worm, cape streaming. Padded so the feet stay in the middle column.
const RIDER_WIDTH = 21
export const RIDER: readonly Sprite[] = [
  ['         .-.', '    _.-~=(")', ' ~-=#####/=#\\--', '      `~-/##|', '         (#)'],
  ['         .-.', '  .~._.-=(")', ' -`-=####/=#\\--', "     ~-'-/##|", '         (#)'],
  ['         .-.', ' _.-~._-=(")', "~' `-=###/=#\\--", '       ~-/##|', '         (#)'],
  ['         .-.', '   .-~._=(")', " ~-'-=###/=#\\--", '     `-~-/##|', '         (#)']
].map((frame) => frame.map((line) => line.padEnd(RIDER_WIDTH)))

/** The same rider with a pennant on a pole in front of them. */
export const RIDER_WITH_PENNANT: readonly Sprite[] = RIDER.map((frame, i) => {
  const [wrap_ = '', head = '', cape = '', robe = '', feet = ''] = frame
  const pole = (line: string, piece = '| ') => line.slice(0, 14) + piece + line.slice(14 + piece.length)
  return [
    `${' '.repeat(14)}${i % 2 ? '|>~' : '|>>'}`.padEnd(RIDER_WIDTH),
    pole(wrap_),
    pole(head),
    `${cape.slice(0, 13)}+-${cape.slice(15)}`,
    pole(robe),
    feet
  ]
})

// The visitors: bucket helmets with goggles, riveted suits and grabbing tongs. They come for melons.
const VISITOR = {
  walk: [
    ['  _I_  ', ' [o=o] ', ' |%#%) ', '  |=|  ', '  / \\  '],
    ['  _I_  ', ' [o=o] ', ' (%#%| ', '  |=|  ', '  ||   ']
  ],
  stand: [['  _I_  ', ' [o=o] ', ' |%#%| ', '  |=|  ', '  U U  ']],
  swing: [
    ['  _I_   <', ' [o=o] / ', ' |%#%|/  ', '  |=|    ', '  | \\    '],
    ['  _I_    ', ' [o=o]   ', ' |%#%|--<', '  |=|    ', '  /  \\   '],
    ['  _I_    ', ' [o=o]   ', ' |%#%|_  ', '  |=|  \\ ', '  / |   v']
  ],
  run: [
    ['  _I_ !', '\\[o=o]/', ' \\%#%/ ', '  |=|  ', '  / >  '],
    ['  _I_ !', '\\[o=o]/', ' \\%#%/ ', '  |=|  ', '  >\\   ']
  ],
  scan: [
    ['  _I_    ', ' [o=o]==o', ' |%#%|/  ', '  |=|    ', '  U U    '],
    ['  _I_    ', ' [o=o]==0', ' |%#%|/  ', '  |=|    ', '  U U    ']
  ],
  shrug: [
    ['  _I_ ? ', '\\[-=-]/ ', ' |%#%|  ', '  |=|   ', '  U U   '],
    ['  _I_ ? ', '_[-=-]_ ', ' |%#%|  ', '  |=|   ', '  U U   ']
  ],
  dizzy: [
    [' * . * ', ' [x=x] ', ' |%#%| ', '  |=|  ', '  U U  '],
    [' . * . ', ' [x=x] ', ' /%#%\\ ', '  |=|  ', '  U U  ']
  ]
} satisfies Record<string, Sprite[]>

export function drawVisitor(
  cells: CellCanvas,
  x: number,
  y: number,
  pose: keyof typeof VISITOR,
  time: number,
  { dir = 1, ink = 1 } = {}
) {
  const frames: Sprite[] = VISITOR[pose]
  const frame = frames[wrap(Math.floor(time * 5), frames.length)]!
  cells.stamp(frame, x + ((widthOf(frame) - 7) / 2) * dir, y, { flip: dir < 0, ink, clear: true })
}

// Their ship is a steam kettle on legs: a chimney, a turning dish, a row of round windows.
export const SHIP = art(`
            ,_,
            |=|         _|_
        __.-'"'-.____.-'_|_'-._
    _.-'==|:::|==|:::|==|:::|=='-._
  .'######|:::|##|:::|##|:::|######'.__
 /##(o)###(o)####(o)####(o)####(o)###\\_)=-
(==:==:==:==:==:==:==:==:==:==:==:==:=)
 \\%%%|%%%%%|%%/-------\\%%|%%%%%|%%%%/
  '-.|%%%%%|%|$$$$$$$$$|%|%%%%%|%.-'
      '-.__|_|$$$$$$$$$|_|__.-'`)
export const SHIP_LEGS = art(`
      _//|    /:::::::\\    |\\\\_
     |___|   /:::::::::\\   |___|`)
export const SHIP_STEAM: readonly Sprite[] = [
  ["':::'               ':::'", " ':'                 ':' "],
  ['.:::.               .:::.', " ':'                 ':' "],
  ["':|:'               ':|:'", "  '                   '  "]
]
export const POD = art(`
       _|_
   _.-'=|='-._
  /#(o)###(o)#\\=-
 (=:==:==:==:==)
  '-.%/---\\%.-'
     '|$$$|'`)
export const POD_LEGS: Sprite = ['  _/ /:::\\ \\_']
export const POD_STEAM: readonly Sprite[] = [["   ':'     ':'"], ['   .:.     .:.'], ["    '       ' "]]

// The great ship is the same tinsmiths' work a hundred times over; its hull is built in great-ship.ts.
export const GREAT_CHIMNEY = art(`
 .===.
 |%%%|
 |=:=|
 |%%%|
 |=:=|`)
export const GREAT_BRIDGE = art(`
        _.--""--._
    _.-'(o)(o)(o)('-._
 .-'|::|==|::|==|::|==|'-.`)
export const GREAT_DISH: readonly Sprite[] = [
  ['  \\_|_/  ', '    |    ', '  _/|\\_  '],
  ['   \\|/   ', '    |    ', '  _/|\\_  ']
]
export const GREAT_FIN = art(`
             _.-/
         _.-':::/
      .-':::::=/
    .':::::==|/
  .':::::==|%/
 /:::::==|%%/
/::::==|%%%/`)
export const GREAT_LEG = art(`
    |%%%|
    |=:=|
    |%%%|
    |=:=|
   /|%%%|\\
  / |=:=| \\
 /__|%%%|__\\
(=:==:==:==:=)`)

// Their melon picker is a stove on wheels: the wheel in front turns the sand over, a net behind
// takes the melons.
export const PICKER = art(`
          ,_,
    _I_   |=|
   [o=o]__|_|___
 .-|%#%|--------'-.
/::|===|::(o)::(o):\\__
|##################|--
'------------------'`)
export const SMALL_PICKER = art(`
  _I_ ,_,
 [o=o]|_|_
/|%#%|::(o)\\_
'---------'`)
/** The wheels it rolls on, as their spokes turn. */
export const WHEEL: readonly Sprite[] = ['-o-', '\\o/', '|o|', '/o\\'].map((spokes) => [
  ' .---. ',
  `( ${spokes} )`,
  " '---' "
])
export const SMALL_WHEEL: readonly Sprite[] = [['(+)'], ['(x)']]
/** The digging wheel with its blades, between two turns. */
export const BLADES: readonly Sprite[] = [
  ['    #    ', ' .--|--. ', '#|--o--|#', " '--|--' ", '    #    '],
  [' #     # ', '  \\---/  ', '  | o |  ', '  /---\\  ', ' #     # ']
]
export const SMALL_BLADES: readonly Sprite[] = [
  ['  #  ', '#-o-#', '  #  '],
  ['# . #', ' (o) ', "# ' #"]
]

// Camps and homes.
export const TENT = art(`
         |>>
        _|_
      .'/#\\'.
    .'#/###\\#'.
  .'##/#.-.#\\##'.
 /###/#/$$$\\#\\###\\
/:::/#/$(o)$\\#\\:::\\`)
export const WELL = art(`
  /==\\
  |()|
 (####)
 (%%%%)`)
export const PALM: readonly Sprite[] = [
  art(`
  .-=\\ /=-.
 /.-=\\Y/=-.\\
 '  / |\\  '
      ||
      |
     ||
    _||_`),
  art(`
   .-=\\ /=-.
  /.-=\\Y/=-.\\
  '  /| \\  '
      ||
      |
     ||
    _||_`)
]
export const FIRE: readonly Sprite[] = [
  [' ( ', ' )\\ ', '/_\\='],
  ['  ) ', ' /( ', '=_\\\\'],
  ['  , ', ' (\\ ', '/_)=']
]
export const GOAT: readonly Sprite[] = [
  [' ___,,', '(###(o>', ' |  | '],
  [' ___,,', '(###(o>', ' /\\ /\\']
]
export const HOPPER: readonly Sprite[] = [
  ['(\\_', "(')>"],
  ['(\\_ ', "(')>", "' ' "]
]
export const BIRD: readonly Sprite[] = [['\\_/'], ['-v-'], ['/^\\']]
export const SLEEPER: readonly Sprite[] = [
  ['      .-. ', '(_####(") '],
  ['      .-.z', '(_####(") ']
]
export const LANTERN: Sprite = ['(o)', ' | ']
export const SHRUB: Sprite = [' ,\\|/, ', "'\\\\|//'"]
export const KITE: Sprite = [' ^ ', '<#>', ' v~']
export const MELON: Sprite = ['(%)']
export const SPROUT: Sprite = [',Y,']
