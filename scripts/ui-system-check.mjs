// Keeps the UI inside its own system (docs/design/STYLEGUIDE.md): tokens instead of raw
// values, the shared recipes instead of hand-assembled states, primitives instead of bare
// elements. It reads class names as text, so it is fast and has no dependencies.
//
//   node scripts/ui-system-check.mjs            every violation, grouped by file
//   node scripts/ui-system-check.mjs --summary  counts per rule and per directory
//   node scripts/ui-system-check.mjs <path>...  only files under these paths
//
// A line that must break a rule says so, on the line or the one above it:
//   // ui-check-ignore raw-button: the whole row is the drag handle
import { readdirSync, readFileSync } from 'node:fs'
import { join, relative, resolve, sep } from 'node:path'

const root = resolve('apps/desktop/src')
const summary = process.argv.includes('--summary')
const only = process.argv
  .slice(2)
  .filter((argument) => !argument.startsWith('--'))
  .map((path) => resolve(path))

/** Primitives define the recipes, so the rules about using them do not apply there. */
const isPrimitive = (file) => file.startsWith('components/ui/')

const palette =
  'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|black|white'
const colorPrefix = 'text|bg|border|ring|outline|fill|stroke|from|via|to|decoration|shadow|divide|caret|accent'
const spacingPrefix =
  'p|px|py|pt|pr|pb|pl|ps|pe|m|mx|my|mt|mr|mb|ml|ms|me|gap|gap-x|gap-y|space-x|space-y|inset|inset-x|inset-y|top|right|bottom|left|h|w|size|min-h|min-w|max-h|max-w|translate-x|translate-y|basis'

const rules = [
  {
    id: 'arbitrary-value',
    why: 'Use a token or a scale step. A value the system lacks becomes a token in main.css first.',
    test: ({ base }) =>
      // `utility-[value]` or an arbitrary property `[property:value]`; selectors and prose are not classes.
      (/^-?[a-z][a-z0-9-]*-\[[^\]]+\](\/\d+)?$/.test(base) || /^\[[a-z-]+:[^\]]+\]$/.test(base)) &&
      // Track templates and viewport fitting have no scale to take a step from.
      !/^(grid-cols|grid-rows)-\[/.test(base) &&
      !/^(max-w|max-h|min-w|min-h|w|h)-\[calc\(/.test(base)
  },
  {
    id: 'raw-color',
    why: 'Color comes from a token (STYLEGUIDE, Color roles), never from the Tailwind palette or a hex value.',
    test: ({ base }) => new RegExp(`^(${colorPrefix})-(${palette})(-\\d+)?(/\\d+)?$`).test(base)
  },
  {
    id: 'off-scale-spacing',
    why: 'Spacing and sizes move in half steps up to 4 and whole steps above; no quarter steps.',
    test: ({ base }) => {
      const match = new RegExp(`^-?(${spacingPrefix})-(\\d+(?:\\.\\d+)?)$`).exec(base)
      if (!match) return false
      const step = Number(match[2])
      const fraction = step % 1
      return fraction !== 0 && (fraction !== 0.5 || step > 4)
    }
  },
  {
    id: 'spacing-rhythm',
    why: 'Padding, margins and gaps move on 4 px steps: 1, 2, 3, 4, 6, 8, then 12, 16 and 24 for layout. 0.5 and 1.5 (2 and 6 px) only inside a control.',
    test: ({ base }) => {
      const match =
        /^-?(p|px|py|pt|pr|pb|pl|ps|pe|m|mx|my|mt|mr|mb|ml|ms|me|gap|gap-x|gap-y|space-x|space-y)-(\d+(?:\.\d+)?)$/.exec(
          base
        )
      return Boolean(match) && ![0, 0.5, 1, 1.5, 2, 3, 4, 6, 8, 12, 16, 24].includes(Number(match[2]))
    }
  },
  {
    id: 'box',
    why: 'Surfaces separate by tone, not by a box (STYLEGUIDE, Surfaces): a box comes from a surface recipe, a hairline is one side where two areas of the same tone meet.',
    test: ({ base, file }) =>
      !isPrimitive(file) && !file.endsWith('.fixture.tsx') && /^(border|border-[248]|divide-[xy](-\d)?)$/.test(base)
  },
  {
    id: 'control-height',
    why: 'A control or a one-line row takes a control height (`h-control-2xs` … `h-control-lg`) or a bar height (`h-bar`, `h-bar-sm`).',
    test: ({ base, file }) =>
      !isPrimitive(file) && !file.endsWith('.fixture.tsx') && /^(min-h|h)-(5|6|7|8|9)$/.test(base)
  },
  {
    id: 'focus-recipe',
    why: 'Focus is `focus-ring`, `focus-ring-inset` or `focus-field`; do not assemble a ring by hand.',
    test: ({ base, variants, file }) =>
      !isPrimitive(file) &&
      (/^(focus|focus-visible|focus-within):/.test(variants) || /(^|:)(group|peer)-focus[^:]*:/.test(variants)
        ? /^(ring|outline|border-ring)/.test(base)
        : /^ring-offset/.test(base))
  },
  {
    id: 'bare-outline-none',
    why: 'Removing the outline needs a focus recipe in its place, or a reason why the element shows focus another way.',
    test: ({ base, variants, file, classes }) =>
      !isPrimitive(file) &&
      variants === '' &&
      /^outline-(none|hidden)$/.test(base) &&
      !classes.some((name) => /^(focus-ring|focus-ring-inset|focus-field|menu-item|sidebar-row)$/.test(name))
  },
  {
    id: 'transition',
    why: 'Use `transition-control` or a named property; `transition-all` animates layout by accident.',
    test: ({ base }) => base === 'transition-all'
  },
  {
    id: 'disabled-opacity',
    why: 'Disabled is always `opacity-50`.',
    test: ({ base, variants }) => /(disabled|aria-disabled)/.test(variants) && /^opacity-(?!50$)\d+$/.test(base)
  },
  {
    id: 'opacity-step',
    why: 'Opacity is 0, 50 or 100. Dim text with a foreground token instead.',
    test: ({ base }) => /^opacity-(?!(0|50|100)$)\d+$/.test(base)
  },
  {
    id: 'softened-color',
    why: 'Do not soften a text token by hand; use the next step of the family (muted, faint, secondary).',
    test: ({ base }) =>
      /^text-(foreground|muted-foreground|chat-foreground[a-z-]*|sidebar-[a-z-]*foreground)\/\d+$/.test(base)
  },
  {
    id: 'wash-step',
    why: 'Hover and current are `bg-accent`, pressed is `bg-accent-pressed`; the washes take no opacity modifier.',
    test: ({ base }) => /^bg-(accent|accent-pressed|sidebar-row-hover|sidebar-row-current)\/\d+$/.test(base)
  },
  {
    id: 'tracking',
    why: 'Only category labels are tracked, and `text-label` already does it.',
    test: ({ base, file }) => !isPrimitive(file) && /^tracking-/.test(base)
  },
  {
    id: 'type-scale',
    why: 'Sizes follow the interface size (14px by default): `text-row` and `text-sm` at the base, `text-reading` one larger for message prose, `text-xs` two smaller, `text-title` (STYLEGUIDE, Typography).',
    test: ({ base }) => /^text-(2xs|3xs|base|lg|xl|[2-9]xl)$/.test(base)
  },
  {
    id: 'font-weight',
    why: 'Two weights: normal and medium. Emphasis an author wrote in Markdown is the one exception and says so.',
    test: ({ base }) => /^font-(thin|extralight|light|semibold|bold|extrabold|black)$/.test(base)
  },
  {
    id: 'radius',
    why: 'Radii are md 8, lg 12, xl 16 and full; xs 4 for small marks (STYLEGUIDE, Radius and elevation).',
    test: ({ base }) => /^rounded(-(t|r|b|l|s|e|tl|tr|bl|br|ss|se|es|ee))?(-(sm|2xl|3xl|4xl))?$/.test(base)
  },
  {
    id: 'elevation',
    why: 'Three elevation levels: a hairline, `shadow-xs` with a border, `shadow-floating`.',
    test: ({ base }) => /^shadow-(2xs|sm|md|lg|xl|2xl|inner)$/.test(base) || base === 'shadow'
  },
  {
    id: 'layer',
    why: 'Two layers: `z-10` inside a surface, `z-50` for floating surfaces.',
    test: ({ base, file }) => !isPrimitive(file) && /^-?z-(?!(10|50)$)\d+$/.test(base)
  },
  {
    id: 'theme-override',
    why: 'Light and dark differ in tokens, not in component classes.',
    test: ({ variants, file }) => !isPrimitive(file) && /(^|:)dark:/.test(variants)
  }
]

const lineRules = [
  {
    id: 'raw-button',
    why: 'Use Button, IconButton or RowButton from components/ui, so size, states and focus come from the system.',
    test: (line, file) => !isPrimitive(file) && /<button\b/.test(line)
  },
  {
    id: 'raw-input',
    why: 'Use Input from components/ui (a textarea that owns its own surface says why).',
    test: (line, file) => !isPrimitive(file) && /<(input|select)\b/.test(line)
  },
  {
    id: 'raw-color',
    why: 'Color comes from a token, never from a hex or rgb value in a component.',
    test: (line) => /(['"`(\s:])#[0-9a-fA-F]{3,8}\b(?!\w)/.test(line) || /\b(rgba?|hsla?|oklch)\(/.test(line)
  },
  {
    id: 'spinner',
    why: 'Loading is `Spinner` (or `WorkingRing` for an agent at work) from components/ui/spinner.',
    test: (line, file) => !isPrimitive(file) && /animate-spin/.test(line)
  },
  {
    id: 'looping-animation',
    why: 'Nothing loops at 60 Hz (GEN-264): work in progress uses `Spinner` or `text-breathe`, an arrival uses `pulse-once`.',
    test: (line) => /\banimate-(pulse|ping|bounce)\b/.test(line)
  }
]

const walk = (directory) =>
  readdirSync(directory, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(join(directory, entry.name)) : [join(directory, entry.name)]
  )

// Rules and output name files relative to `root` with `/`, whatever the platform's separator.
const sourceName = (path) => relative(root, path).split(sep).join('/')
const files = walk(root)
  .filter((path) => /\.tsx?$/.test(path) && !`/${sourceName(path)}`.includes('/generated/'))
  .filter((path) => only.length === 0 || only.some((prefix) => path.startsWith(prefix)))
  .sort()

/** Splits `hover:data-[state=open]:bg-accent/50` into its variants and its utility. */
function split(token) {
  let depth = 0
  let last = 0
  for (let index = 0; index < token.length; index += 1) {
    const character = token[index]
    if (character === '[' || character === '(') depth += 1
    else if (character === ']' || character === ')') depth -= 1
    else if (character === ':' && depth === 0) last = index + 1
  }
  return { variants: token.slice(0, last), base: token.slice(last).replace(/^!|!$/g, '') }
}

const literal = /'((?:[^'\\\n]|\\.)*)'|"((?:[^"\\\n]|\\.)*)"|`((?:[^`\\]|\\.)*)`/g
const classLike = /^[!-]?[a-z0-9@*&[(][^\s]*$/
const ignored = (lines, index, id) =>
  [lines[index], lines[index - 1] ?? ''].some((line) => {
    const match = /ui-check-ignore ([a-z-]+(?:,\s*[a-z-]+)*)\s*:\s*\S/.exec(line)
    return match?.[1].split(/,\s*/).includes(id)
  })

const violations = []
for (const path of files) {
  const file = sourceName(path)
  const lines = readFileSync(path, 'utf8').split('\n')
  lines.forEach((line, index) => {
    if (/^\s*(\/\/|\*|\/\*)/.test(line) || /^\s*import\b/.test(line)) return
    const report = (rule, detail) => {
      if (!ignored(lines, index, rule.id)) violations.push({ file, line: index + 1, rule, detail })
    }
    for (const rule of lineRules) if (rule.test(line, file)) report(rule, line.trim().slice(0, 96))
    for (const match of line.matchAll(literal)) {
      const classes = (match[1] ?? match[2] ?? match[3] ?? '').split(/\s+/).filter((name) => classLike.test(name))
      for (const name of classes) {
        const { variants, base } = split(name)
        for (const rule of rules) if (rule.test({ base, variants, file, classes })) report(rule, name)
      }
    }
  })
}

if (summary) {
  const count = (key) =>
    Object.entries(
      violations.reduce((totals, violation) => ({ ...totals, [key(violation)]: (totals[key(violation)] ?? 0) + 1 }), {})
    ).sort((a, b) => b[1] - a[1])
  console.log('By rule')
  for (const [id, total] of count((violation) => violation.rule.id))
    console.log(`  ${String(total).padStart(4)}  ${id}`)
  console.log('By directory')
  for (const [directory, total] of count((violation) => violation.file.split('/').slice(0, 2).join('/')))
    console.log(`  ${String(total).padStart(4)}  ${directory}`)
} else {
  let current
  for (const violation of violations) {
    if (violation.file !== current) {
      current = violation.file
      console.log(`\napps/desktop/src/${current}`)
    }
    console.log(`  ${String(violation.line).padStart(4)}  ${violation.rule.id.padEnd(18)} ${violation.detail}`)
  }
  const explained = [...new Set(violations.map((violation) => violation.rule))]
  if (explained.length) console.log(`\n${explained.map((rule) => `${rule.id}: ${rule.why}`).join('\n')}`)
}
console.log(
  violations.length
    ? `\n${violations.length} UI system violations in ${new Set(violations.map((violation) => violation.file)).size} files.`
    : `UI system check passed: ${files.length} files.`
)
process.exit(violations.length ? 1 : 0)
