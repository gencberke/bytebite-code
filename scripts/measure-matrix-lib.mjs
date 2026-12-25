import { isDeepStrictEqual } from 'node:util'

/**
 * Declarative performance & ablation matrix definitions and helpers.
 *
 * HOW TO MAINTAIN THIS REGISTRY WHEN FEATURES CHANGE:
 * - Adding a feature or ablation: append one entry to `MATRIX_CASES` below with a
 *   unique `id`, logical `group`, `tags`, `workload` (must exist in
 *   `tests/native/measurement-workloads.mjs`), and `env` overrides.
 * - Retiring a feature: remove its entry (or temporarily set `enabled: false` with a
 *   reason comment) so `pnpm native:matrix --group ...` stays truthful.
 * - Adding a new workload: create `tests/native/measurement-<feature>.mjs`, register
 *   it in `tests/native/measurement-workloads.mjs`, then reference it here.
 */

/**
 * Permanent, dynamic performance case registry.
 * Each case maps directly onto `scripts/native-measure.mjs` + `BYTEBITE_CODE_MEASURE_*`.
 */
export const MATRIX_CASES = [
  ...['medium', 'max'].map((level) => ({
    id: level === 'medium' ? 'sidebar-40' : 'sidebar-80',
    group: 'sidebar',
    tags: ['sidebar', 'translucency'],
    workload: 'sidebar',
    env: {
      BYTEBITE_CODE_MEASURE_MODE: 'dark',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WINDOW_SIZE: '1280x850',
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: level
    },
    description:
      level === 'medium'
        ? 'Expand Projects and scroll both views with 200 Sessions'
        : 'Repeat Activity scrolling and six sidebar reversals three times, then measure recovery'
  })),
  // ── Appearance & Window Material Ablations ────────────────────────────────
  {
    id: 'idle-off-full',
    group: 'appearance',
    tags: ['idle', 'gpu', 'baseline'],
    workload: 'idle-window',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'off', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Opaque baseline window at rest with default Full motion',
    enabled: true
  },
  {
    id: 'idle-translucent-40-full',
    group: 'appearance',
    tags: ['idle', 'gpu', 'translucency'],
    workload: 'idle-window',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: '40% translucent (NSVisualEffectView) window at rest with Full motion',
    enabled: true
  },
  {
    id: 'idle-translucent-60-full',
    group: 'appearance',
    tags: ['idle', 'gpu', 'translucency'],
    workload: 'idle-window',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'high', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: '60% translucent (NSVisualEffectView) window at rest with Full motion',
    enabled: true
  },
  {
    id: 'idle-translucent-80-full',
    group: 'appearance',
    tags: ['idle', 'gpu', 'translucency'],
    workload: 'idle-window',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'max', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: '80% translucent (NSVisualEffectView) window at rest with Full motion',
    enabled: true
  },
  {
    id: 'idle-translucent-40-nobackdrop',
    group: 'appearance',
    tags: ['idle', 'gpu', 'translucency', 'ablation'],
    workload: 'idle-window',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_BACKDROP: 'none'
    },
    description: '40% translucent with Full motion and CSS backdrop-filter stripped (isolates composer blur)',
    enabled: true
  },

  // ── Side Panel, Markdown Preview & Idle Runtime Journey ───────────────────
  {
    id: 'markdown-panel-off',
    group: 'markdown',
    tags: ['markdown', 'memory', 'idle-runtime', 'side-panel'],
    workload: 'side-panel-markdown',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'off', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Attached idle Codex runtime + large Markdown source/preview/scroll/focus/close in Off mode',
    enabled: true
  },
  {
    id: 'markdown-panel-40',
    group: 'markdown',
    tags: ['markdown', 'memory', 'translucency', 'side-panel'],
    workload: 'side-panel-markdown',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Attached idle Codex runtime + large Markdown source/preview/scroll/focus/close at 40% transparency',
    enabled: true
  },

  // ── Active Motion, Working Animations & Streaming Ablations ───────────────
  // Measures real Spinner + text-breathe continuous working animations (8 s)
  // followed by a 10 s paced streaming reply with BYTEBITE_CODE_MEASURE_FRAMES=none
  // so no artificial rAF recorder distorts GPU/CPU on translucent surfaces.
  {
    id: 'motion-off-full',
    group: 'motion',
    tags: ['motion', 'streaming', 'gpu', 'baseline'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'off',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none'
    },
    description: 'Opaque window during active working animations (8 s) and 10 s streaming with Full motion',
    enabled: true
  },
  {
    id: 'motion-translucent-full',
    group: 'motion',
    tags: ['motion', 'streaming', 'gpu', 'translucency'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none'
    },
    description:
      '40% translucent (NSVisualEffectView) window during working animations (8 s) and streaming with Full motion',
    enabled: true
  },
  {
    id: 'motion-translucent-reduced',
    group: 'motion',
    tags: ['motion', 'streaming', 'gpu', 'translucency'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'reduced',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none'
    },
    description:
      '40% translucent window during working (8 s) and streaming with Reduced motion (isolates animation cost)',
    enabled: true
  },

  // Streaming ablations over the 40% window (pre-M2 final pass): what the composer's blur,
  // the scroller's fade mask and the translucent conversation panel each cost while a Turn
  // works and streams. Compare each with motion-translucent-full and motion-off-full.
  {
    id: 'motion-translucent-nobackdrop',
    group: 'translucency',
    tags: ['motion', 'streaming', 'gpu', 'translucency', 'ablation'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none',
      BYTEBITE_CODE_MEASURE_BACKDROP: 'none'
    },
    description: '40% translucent while working and streaming, CSS backdrop-filter stripped (composer blur cost)',
    enabled: true
  },
  {
    id: 'motion-translucent-nomask',
    group: 'translucency',
    tags: ['motion', 'streaming', 'gpu', 'translucency', 'ablation'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none',
      BYTEBITE_CODE_MEASURE_PAGE: 'nomask'
    },
    description: '40% translucent while working and streaming, every mask-image removed (scroller fade cost)',
    enabled: true
  },
  {
    id: 'motion-translucent-contentopaque',
    group: 'translucency',
    tags: ['motion', 'streaming', 'gpu', 'translucency', 'ablation'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none',
      BYTEBITE_CODE_MEASURE_PAGE: 'content-opaque'
    },
    description: '40% translucent while working and streaming, conversation panel painted opaque',
    enabled: true
  },
  {
    id: 'motion-translucent-80-full',
    group: 'translucency',
    tags: ['motion', 'streaming', 'gpu', 'translucency'],
    workload: 'short-reply',
    env: {
      BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'max',
      BYTEBITE_CODE_MEASURE_MOTION: 'full',
      BYTEBITE_CODE_MEASURE_WORKING_SECONDS: '8',
      BYTEBITE_CODE_MEASURE_FRAMES: 'none'
    },
    description: '80% translucent while working and streaming with Full motion (the most see-through setting)',
    enabled: true
  },
  {
    id: 'idle-translucent-40-reduced',
    group: 'translucency',
    tags: ['idle', 'gpu', 'translucency', 'ocean'],
    workload: 'idle-window',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'reduced' },
    description:
      '40% translucent at rest with Reduced motion (the ocean scene stills; compare idle-translucent-40-full)',
    enabled: true
  },

  // ── Core App Health (Streaming, Navigation, Memory) ───────────────────────
  {
    id: 'short-reply-off',
    group: 'core',
    tags: ['streaming', 'cpu', 'baseline'],
    workload: 'short-reply',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'off', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Short streamed reply CPU, RSS and frame cadence in Off mode',
    enabled: true
  },
  {
    id: 'short-reply-40',
    group: 'core',
    tags: ['streaming', 'cpu', 'translucency'],
    workload: 'short-reply',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Short streamed reply CPU, RSS and frame cadence at 40% transparency',
    enabled: true
  },
  {
    id: 'memory-large-output',
    group: 'core',
    tags: ['memory', 'timeline'],
    workload: 'memory',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'off', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: '5 MiB command output open/close 5x and 60 s memory return',
    enabled: true
  },
  // Long-Session health (pre-M2 final pass): the 40% window over real-sized history.
  {
    id: 'settings-over-reply-40',
    group: 'core',
    tags: ['streaming', 'cpu', 'translucency'],
    workload: 'covered-reply',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Short reply streaming under open Settings at 40% (blurred dialog over a moving transcript)',
    enabled: true
  },
  {
    id: 'navigation-long-40',
    group: 'core',
    tags: ['navigation', 'memory', 'translucency'],
    workload: 'navigation-long',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Session switching on the 10x-history store at 40%: click to history, reads, cache and RSS',
    enabled: true
  },
  {
    id: 'scroll-back-40',
    group: 'core',
    tags: ['timeline', 'memory', 'translucency'],
    workload: 'scroll-back',
    env: { BYTEBITE_CODE_MEASURE_TRANSLUCENCY: 'medium', BYTEBITE_CODE_MEASURE_MOTION: 'full' },
    description: 'Scroll a 2,000-item Session to its first Turn and back at 40%: frames, page reads, resident history',
    enabled: true
  }
]

export const MATRIX_GROUPS = [...new Set(MATRIX_CASES.map((entry) => entry.group))]
export const MATRIX_TAGS = [...new Set(MATRIX_CASES.flatMap((entry) => entry.tags))]

export const MATRIX_USAGE = [
  'Usage: pnpm native:matrix [--group <all|appearance|markdown|motion|translucency|core|sidebar>] [--tag <tag>] [--case <id1,id2>]',
  '                          [--runs <1-10>] [--idle-seconds <n>] [--bracket-seconds <n>] [--build]',
  '       pnpm native:matrix --list',
  '       pnpm native:matrix --dry-run [selection options]',
  '       pnpm native:matrix --case <sidebar-40|sidebar-80> --paired <stageA> <stageB>',
  '       pnpm native:matrix --compare <runDirA> <runDirB>'
].join('\n')

const SWITCHES = new Set(['--list', '--dry-run', '--build'])
const VALUE_OPTIONS = new Set(['--group', '--tag', '--case', '--runs', '--idle-seconds', '--bracket-seconds'])

/**
 * Strictly validate CLI arguments before touching any build or opening any window.
 * Unknown flags, merged shell words, duplicate options, or empty selections throw.
 */
export function parseMatrixArguments(argv, cases = MATRIX_CASES) {
  const activeCases = cases.filter((entry) => entry.enabled !== false)
  const flags = new Set()
  const values = {}
  let compare = null
  let paired = null

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i]
    if (arg === '--paired') {
      const paths = argv.slice(i + 1, i + 3)
      if (paired || paths.length !== 2 || paths.some((p) => !p || p.startsWith('-')))
        throw new Error('--paired needs two stage directories')
      paired = paths
      i += 2
      continue
    }
    if (arg === '--compare') {
      if (compare) throw new Error('--compare was given more than once')
      const a = argv[i + 1]
      const b = argv[i + 2]
      if (!a || a.startsWith('-') || !b || b.startsWith('-'))
        throw new Error('--compare needs two run directories: --compare <runDirA> <runDirB>')
      compare = [a, b]
      i += 2
      continue
    }
    if (SWITCHES.has(arg)) {
      flags.add(arg)
      continue
    }
    if (VALUE_OPTIONS.has(arg)) {
      const value = argv[i + 1]
      if (value === undefined || value === '' || value.startsWith('-'))
        throw new Error(`${arg} needs a value${value === undefined ? '' : `, not '${value}'`}`)
      if (arg in values) throw new Error(`${arg} was given more than once`)
      values[arg] = value
      i += 1
      continue
    }
    throw new Error(`Unknown argument '${arg}'`)
  }

  if (
    paired &&
    (compare || [...flags].some((f) => f !== '--dry-run') || Object.keys(values).length !== 1 || !values['--case'])
  )
    throw new Error('--paired requires a single --case and no other execution options')
  if (compare && (flags.size > 0 || Object.keys(values).length > 0))
    throw new Error('--compare cannot be combined with execution or selection flags')
  if (flags.has('--list') && (flags.has('--build') || Object.keys(values).length > 0))
    throw new Error('--list takes no other options')

  const runsRaw = values['--runs'] ?? '1'
  const runs = Number(runsRaw)
  if (!/^\d+$/.test(runsRaw) || runs < 1 || runs > 10)
    throw new Error(`--runs needs a whole number from 1 to 10, not '${runsRaw}'`)

  const parseSeconds = (flag) => {
    if (!(flag in values)) return undefined
    const raw = values[flag]
    const n = Number(raw)
    if (!/^\d+$/.test(raw) || n < 2 || n > 600)
      throw new Error(`${flag} needs a whole number of seconds from 2 to 600, not '${raw}'`)
    return n
  }
  const idleSeconds = parseSeconds('--idle-seconds')
  const bracketSeconds = parseSeconds('--bracket-seconds')

  const groups = [...new Set(activeCases.map((entry) => entry.group))]
  const tags = [...new Set(activeCases.flatMap((entry) => entry.tags))]
  const byId = new Map(activeCases.map((entry) => [entry.id, entry]))

  let selected = activeCases
  if (values['--case']) {
    const requestedIds = values['--case']
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    if (!requestedIds.length) throw new Error('--case needs at least one case id')
    selected = requestedIds.map((id) => {
      const found = byId.get(id)
      if (!found) throw new Error(`Unknown case '${id}'. Available: ${activeCases.map((c) => c.id).join(', ')}`)
      return found
    })
  } else {
    if (values['--group'] && values['--group'] !== 'all') {
      if (!groups.includes(values['--group']))
        throw new Error(`Unknown group '${values['--group']}'. Available: all, ${groups.join(', ')}`)
      selected = selected.filter((entry) => entry.group === values['--group'])
    }
    if (values['--tag']) {
      if (!tags.includes(values['--tag']))
        throw new Error(`Unknown tag '${values['--tag']}'. Available: ${tags.join(', ')}`)
      selected = selected.filter((entry) => entry.tags.includes(values['--tag']))
    }
  }

  if (paired && (selected.length !== 1 || selected[0].workload !== 'sidebar'))
    throw new Error('--paired requires one sidebar case')
  if (!selected.length) throw new Error('Selection matched zero enabled cases')

  return {
    list: flags.has('--list'),
    dryRun: flags.has('--dry-run'),
    build: flags.has('--build'),
    compare,
    paired,
    runs,
    idleSeconds,
    bracketSeconds,
    selected
  }
}

/**
 * Inspect a `ps -axo pid,pcpu,comm` table for known GPU/CPU measurement contaminants
 * (screen capture, Computer Use, or heavy unrelated processes).
 */
export function detectDesktopNoise(psOutput, { cpuThreshold = 25 } = {}) {
  const contaminants = []
  const heavy = []
  for (const line of psOutput.split('\n')) {
    const trimmed = line.trim()
    if (!trimmed) continue
    const match = /^(\d+)\s+([\d.]+)\s+(.+)$/.exec(trimmed)
    if (!match) continue
    const pid = Number(match[1])
    const cpu = Number(match[2])
    const command = match[3]
    const base = command.split('/').at(-1) ?? command
    if (/^(replayd|screencapture|SkyComputerUseService)$/i.test(base)) {
      contaminants.push({ pid, cpu, name: base })
    } else if (cpu >= cpuThreshold && !/^(WindowServer|kernel_task|bytebite-code-desktop|ByteBite Code)$/i.test(base)) {
      heavy.push({ pid, cpu, name: base })
    }
  }
  return {
    clean: contaminants.length === 0 && heavy.length === 0,
    contaminants,
    heavy: heavy.sort((a, b) => b.cpu - a.cpu).slice(0, 5)
  }
}

const fmt = (value, digits = 1) => (Number.isFinite(value) ? value.toFixed(digits) : '-')
const mib = (bytes) => (Number.isFinite(bytes) ? `${(bytes / 1024 / 1024).toFixed(1)} MiB` : '-')

/** Build a readable Markdown comparison report for a completed matrix run. */
// Two builds of one commit with as many uncommitted files can hold different edits, so the
// uncommitted files' digest is part of the identity shown.
const shortSource = (source) => {
  const files = source?.uncommittedFiles ?? '?'
  const digest = files !== 0 && source?.uncommittedSha256 ? `, digest ${source.uncommittedSha256.slice(0, 8)}` : ''
  return `\`${source?.commit?.slice(0, 8) ?? 'unknown'}\` (uncommitted files: ${files}${digest})`
}

const UNSTABLE = ' — its source changed while it was built, so it matches no single commit'
const UNKNOWN_STABILITY = ' — recorded before build stability was, so whether its source changed while built is unknown'
const stabilityNote = (build) => (build.unstable ? UNSTABLE : build.stabilityUnknown ? UNKNOWN_STABILITY : '')

function measuredLines(matrix) {
  const { builds, mixed, stale } = measuredBuilds(matrix)
  if (!builds.length) return [`- **Measured build:** unknown (no workload identity recorded)`]
  if (mixed)
    return [
      `- **Measured builds: MIXED.** Cases ran different staged builds; compare within one build only.`,
      ...builds.map((build) => `  - ${shortSource(build.source)}${stabilityNote(build)}: ${build.cases.join(', ')}`)
    ]
  return [
    `- **Measured build:** ${shortSource(builds[0].source)}${stale ? ' — NOT the checkout above: restage before reading these as current' : ''}${stabilityNote(builds[0])}`
  ]
}

/**
 * The lines that say what a comparison compares: each side's measured builds and its warnings, so
 * a delta is never read as one commit's effect when it is not.
 */
export function comparisonHeader(baseline, candidate) {
  const side = (label, matrix) => {
    const { builds, mixed, stale, unstable, stabilityUnknown } = measuredBuilds(matrix)
    const sources = builds.length ? builds.map((build) => shortSource(build.source)).join(', ') : 'unknown'
    const warnings = [
      mixed && 'mixed builds',
      stale && 'not the checkout that ran it',
      unstable && 'source changed during the build',
      stabilityUnknown && 'build stability unknown'
    ].filter(Boolean)
    const lines = [`${label}: ${sources}${warnings.length ? ` — WARNING: ${warnings.join('; ')}` : ''}`]
    // Mixed builds name the cases each one measured, so a delta can be read within one build.
    if (mixed) for (const build of builds) lines.push(`  ${shortSource(build.source)}: ${build.cases.join(', ')}`)
    return lines
  }
  return [...side('Baseline', baseline), ...side('Candidate', candidate)]
}

/**
 * The builds a matrix measured, from each case's workload record, and whether they disagree with
 * one another or with the checkout that ran the matrix: a staged build can be older than it.
 */
export function measuredBuilds(matrix) {
  const key = (source) => `${source?.commit ?? 'unknown'}:${source?.uncommittedSha256 ?? ''}`
  const builds = new Map()
  for (const c of matrix.cases ?? []) {
    if (!c.measured?.source) continue
    const id = key(c.measured.source)
    if (!builds.has(id))
      builds.set(id, {
        stage: c.measured.stage,
        source: c.measured.source,
        unstable: false,
        stabilityUnknown: false,
        cases: []
      })
    const build = builds.get(id)
    build.unstable ||= c.measured.sourceChangedDuringBuild === true
    // Records from before the flag existed cannot say either way.
    build.stabilityUnknown ||= typeof c.measured.sourceChangedDuringBuild !== 'boolean'
    build.cases.push(c.id)
  }
  const list = [...builds.values()]
  return {
    builds: list,
    mixed: list.length > 1,
    stale: list.some((build) => key(build.source) !== key(matrix.source)),
    unstable: list.some((build) => build.unstable),
    stabilityUnknown: list.some((build) => !build.unstable && build.stabilityUnknown)
  }
}

export function formatMatrixReport(matrix) {
  const lines = [
    `# Performance Matrix Report`,
    '',
    `- **Created:** ${matrix.createdAt}`,
    `- **Runner checkout:** ${shortSource(matrix.source)}`,
    ...measuredLines(matrix),
    `- **Machine:** ${matrix.machine?.model ?? 'unknown'} · macOS ${matrix.machine?.macos ?? '?'} · ${matrix.machine?.cpus ?? '?'} cores`,
    `- **Desktop noise check:** ${matrix.noise?.clean ? 'clean (no screen capture / Computer Use / heavy background apps)' : 'NOISY — see details below'}`
  ]
  if (matrix.noise && !matrix.noise.clean) {
    if (matrix.noise.contaminants.length)
      lines.push(
        `  - Contaminants: ${matrix.noise.contaminants.map((c) => `${c.name} (pid ${c.pid}, ${c.cpu}% CPU)`).join(', ')}`
      )
    if (matrix.noise.heavy.length)
      lines.push(
        `  - Heavy background processes: ${matrix.noise.heavy.map((h) => `${h.name} (${h.cpu}% CPU)`).join(', ')}`
      )
  }

  for (const c of matrix.cases) {
    if (c.incompleteMetrics?.length) lines.push('', c.id + ' has partial samples for ' + c.incompleteMetrics.join(', '))
  }
  const idleCases = matrix.cases.filter((c) => c.workload === 'idle-window')
  if (idleCases.length) {
    lines.push(
      '',
      '## Appearance & Idle Window Ablation',
      '',
      '| Case | Status | GPU closed -> open (delta) | Host CPU (ms/s) | Host wakes/s | WebContent (ms/s / footprint) | WebKit.GPU (ms/s / footprint) | HID resets |',
      '| --- | --- | --- | --- | --- | --- | --- | --- |'
    )
    for (const c of idleCases) {
      const m = c.metrics ?? {}
      const closed =
        Number.isFinite(m['idle.closedBefore.deviceGpuPercent']) &&
        Number.isFinite(m['idle.closedAfter.deviceGpuPercent'])
          ? (m['idle.closedBefore.deviceGpuPercent'] + m['idle.closedAfter.deviceGpuPercent']) / 2
          : m['idle.closedBefore.deviceGpuPercent']
      const gpuCell = `${fmt(closed, 1)}% -> ${fmt(m['idle.open.deviceGpuPercent'], 1)}% (${m['idle.delta.deviceGpuPercent'] >= 0 ? '+' : ''}${fmt(m['idle.delta.deviceGpuPercent'], 1)}%)`
      const webCell = `${fmt(m['idle.open.webContentCpuMsPerSec'], 2)} / ${mib(m['idle.open.webContentFootprintBytes'])}`
      const wkGpuCell = `${fmt(m['idle.open.webkitGpuCpuMsPerSec'], 2)} / ${mib(m['idle.open.webkitGpuFootprintBytes'])}`
      lines.push(
        `| \`${c.id}\` | ${c.status} | ${gpuCell} | ${fmt(m['idle.open.hostCpuMsPerSec'], 2)} | ${fmt(m['idle.open.hostIdleWakeupsPerSec'], 2)} | ${webCell} | ${wkGpuCell} | ${fmt(m['idle.open.hidResets'], 0)} |`
      )
    }
  }

  const mdCases = matrix.cases.filter((c) => c.workload === 'side-panel-markdown')
  if (mdCases.length) {
    lines.push(
      '',
      '## Side Panel Markdown & Idle Runtime Journey',
      '',
      '| Case | Status | Idle host wakes/s | Source WC peak | Preview WC peak | Preview +4s GPU peak | Scroll WC peak | Focus+Tab WC peak | Settle WC ratio | Preview toggle |',
      '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |'
    )
    for (const c of mdCases) {
      const m = c.metrics ?? {}
      const toggleMs = m['markdown.togglePreview.renderMs'] ?? m['markdown.togglePreview.durationMs']
      lines.push(
        `| \`${c.id}\` | ${c.status} | ${fmt(m['markdown.idleWithRuntime.hostIdleWakeupsPerSec'], 2)} | ${mib(m['markdown.openSource.webContentPeakFootprintBytes'])} | ${mib(m['markdown.togglePreview.webContentPeakFootprintBytes'])} | ${mib(m['markdown.togglePreview.webkitGpuPeakFootprintBytes'])} | ${mib(m['markdown.scrollPreview.webContentPeakFootprintBytes'])} | ${mib(m['markdown.focusAndTabChurn.webContentPeakFootprintBytes'])} | ${fmt(m['markdown.settle.webContentLastRatio'], 3)} | ${fmt(toggleMs, 0)} ms |`
      )
    }
  }

  const replyCases = matrix.cases.filter((c) => c.workload === 'short-reply')
  if (replyCases.length) {
    lines.push(
      '',
      '## Active Motion & Streaming Ablation',
      '',
      '| Case | Status | Idle GPU% | Working GPU% (anims) | Stream GPU% | Working WC CPU (ms/s) | Stream WC CPU (ms/s) | Stream Energy (H+WC J) | Stream WC Peak |',
      '| --- | --- | --- | --- | --- | --- | --- | --- | --- |'
    )
    for (const c of replyCases) {
      const m = c.metrics ?? {}
      const totalEnergy =
        Number.isFinite(m['reply.stream.hostEnergyJ']) && Number.isFinite(m['reply.stream.webContentEnergyJ'])
          ? m['reply.stream.hostEnergyJ'] + m['reply.stream.webContentEnergyJ']
          : null
      const workAnims = Number.isFinite(m['reply.working.runningAnimations'])
        ? ` (${m['reply.working.runningAnimations']})`
        : ''
      lines.push(
        `| \`${c.id}\` | ${c.status} | ${fmt(m['reply.idle.deviceGpuMedianPercent'], 1)}% | ${fmt(m['reply.working.deviceGpuMedianPercent'], 1)}%${workAnims} | ${fmt(m['reply.stream.deviceGpuMedianPercent'], 1)}% | ${fmt(m['reply.working.webContentCpuMsPerSec'], 1)} | ${fmt(m['reply.stream.webContentCpuMsPerSec'], 1)} | ${fmt(totalEnergy, 2)} J | ${mib(m['reply.stream.webContentPeakFootprintBytes'])} |`
      )
    }
  }

  const sidebarCases = matrix.cases.filter((c) => c.workload === 'sidebar')
  if (sidebarCases.length) {
    lines.push(
      '',
      '## Sidebar · 200 Sessions',
      '',
      '| Case | Phase | App peak | WebContent RSS peak | CPU % | Frame p95 (ms) | Idle wakeups/s |',
      '| --- | --- | --- | --- | --- | --- | --- |'
    )
    for (const c of sidebarCases) {
      const m = c.metrics ?? {}
      if (c.status !== 'passed') {
        lines.push(`| ${c.id} | FAILED | — | — | — | — | — |`)
        continue
      }
      for (const key of Object.keys(m).filter((key) => key.endsWith('.peakBytes'))) {
        const phase = key.split('.')[0]
        lines.push(
          `| ${c.id} | ${phase} | ${mib(m[key])} | ${mib(m[phase + '.webRssPeakBytes'])} | ${fmt(m[phase + '.cpuPercent'])} | ${fmt(m[phase + '.frameP95Ms'])} | ${fmt(m[phase + '.idleWakeupsPerSec'])} |`
        )
      }
    }
    for (const c of sidebarCases) {
      const m = c.metrics ?? {}
      if (c.status !== 'passed') lines.push('', c.id + ' failed. ' + c.error)
      else {
        lines.push('', c.id + ' · ' + c.conditions.profile.power)
        if ('toggle.growthBytes' in m)
          lines.push(
            '',
            `Third minus first peak during scrolling ${mib(m['scroll.growthBytes'])} and toggling ${mib(m['toggle.growthBytes'])}. Final five-second median after 30 seconds idle ${mib(m['recovery.tailBytes'])}.`
          )
      }
    }
  }

  const otherCases = matrix.cases.filter(
    (c) => !['idle-window', 'side-panel-markdown', 'short-reply', 'sidebar'].includes(c.workload)
  )
  if (otherCases.length) {
    lines.push('', '## Other Workloads', '', '| Case | Workload | Status | Key Metrics |', '| --- | --- | --- | --- |')
    for (const c of otherCases) {
      const entries = Object.entries(c.metrics ?? {})
        .slice(0, 6)
        .map(([k, v]) => `${k}=${Number.isFinite(v) ? fmt(v, 2) : v}`)
        .join(', ')
      lines.push(`| \`${c.id}\` | \`${c.workload}\` | ${c.status} | ${entries || '-'} |`)
    }
  }

  return `${lines.join('\n')}\n`
}

/** Compare matching case metrics between two completed `matrix.json` records. */
export function compareMatrices(baseline, candidate) {
  const byId = (matrix) => new Map((matrix.cases ?? []).map((c) => [c.id, c]))
  const left = byId(baseline)
  const right = byId(candidate)
  const rows = []
  const machine = ({ platform, arch, osRelease, model, cpu, cpus, memoryBytes, macos } = {}) => ({
    platform,
    arch,
    osRelease,
    model,
    cpu,
    cpus,
    memoryBytes,
    macos
  })
  const sameMachine = isDeepStrictEqual(machine(baseline.machine), machine(candidate.machine))
  const ids = new Set([
    ...left.keys(),
    ...right.keys(),
    ...(baseline.options?.cases ?? []),
    ...(candidate.options?.cases ?? [])
  ])
  for (const caseId of ids) {
    const a = left.get(caseId)
    const b = right.get(caseId)
    if (!a || !b) {
      rows.push({ caseId, issue: 'Missing case in ' + (!a ? 'baseline' : 'candidate') })
      continue
    }
    if ([a, b].some((c) => c.status !== 'passed' || c.measured?.sourceChangedDuringBuild)) {
      rows.push({ caseId, issue: 'Failed case or unstable measured build' })
      continue
    }
    if (
      !sameMachine ||
      a.workload !== b.workload ||
      !isDeepStrictEqual(a.env, b.env) ||
      !isDeepStrictEqual(a.conditions, b.conditions)
    ) {
      rows.push({ caseId, issue: 'Different machine, workload or conditions' })
      continue
    }
    const partial = new Set([...(a.incompleteMetrics ?? []), ...(b.incompleteMetrics ?? [])])
    const keys = new Set([...partial, ...Object.keys(a.metrics ?? {}), ...Object.keys(b.metrics ?? {})])
    if (!keys.size) rows.push({ caseId, issue: 'No metrics' })
    for (const metric of keys) {
      if (partial.has(metric)) {
        rows.push({ caseId, metric, issue: 'Incomplete run coverage' })
        continue
      }
      const before = a.metrics?.[metric],
        after = b.metrics?.[metric]
      if (!Number.isFinite(before) || !Number.isFinite(after)) {
        rows.push({
          caseId,
          metric,
          issue: 'Missing metric in ' + (!Number.isFinite(before) ? 'baseline' : 'candidate')
        })
        continue
      }
      const delta = after - before
      rows.push({ caseId, metric, before, after, delta, pct: before !== 0 ? (delta / Math.abs(before)) * 100 : null })
    }
  }
  return rows
}
