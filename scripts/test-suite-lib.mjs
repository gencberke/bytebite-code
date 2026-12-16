/**
 * Pure planning, argument parsing, anti-manipulation audit, and reporting
 * helpers for `scripts/test-suite.mjs`.
 *
 * Kept side-effect-minimal so `tests/tooling/test-suite.test.mjs` can verify
 * every CLI rule, manifest invariant, and truthfulness guarantee without
 * launching any OS windows.
 */
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'
import { Linter } from 'eslint'
import { DOMAINS, EVIDENCE_TIERS, HOLISTIC_JOURNEYS } from '../tests/domain-manifest.mjs'
import { MATRIX_CASES } from './measure-matrix-lib.mjs'

export const ALL_LAYERS = ['app', 'component', 'tooling', 'engine', 'native', 'measure']
export const HEADLESS_LAYERS = ['app', 'component', 'tooling', 'engine']

export const SUITE_USAGE = [
  'Usage:',
  '  pnpm test:suite --list',
  '  pnpm test:suite --audit',
  '  pnpm test:suite (--all | --domain <id1,id2> | --tag <tag> | --journey <id1,id2>)',
  '                  [--layer <app,component,tooling,engine,native,measure>]',
  '                  [--native] [--measure] [--live] [--built] [--release] [--dry-run]',
  '',
  'Window safety (D-48):',
  '  Headless layers (app, component, tooling, engine) run by default.',
  '  Window-opening native and measurement layers require explicit --native / --measure.',
  '  Live installed provider suites require explicit --native --live.'
].join('\n')

const SWITCHES = new Set([
  '--list',
  '--audit',
  '--all',
  '--native',
  '--measure',
  '--live',
  '--built',
  '--release',
  '--dry-run'
])
const VALUE_OPTIONS = new Set(['--domain', '--tag', '--journey', '--layer'])

/**
 * Strictly parse and validate `pnpm test:suite` arguments.
 * Rejects typos, merged shell words, conflicting flags, and accidental window launches.
 */
export function parseSuiteArguments(argv, { domains = DOMAINS, journeys = HOLISTIC_JOURNEYS } = {}) {
  const activeDomains = domains.filter((d) => d.enabled !== false)
  const activeJourneys = journeys.filter((j) => j.enabled !== false)
  const flags = new Set()
  const values = {}

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i]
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

  if (flags.has('--list') && (flags.size > 1 || Object.keys(values).length > 0))
    throw new Error('--list takes no other options')
  if (flags.has('--audit') && (flags.size > 1 || Object.keys(values).length > 0))
    throw new Error('--audit takes no other options')

  if (flags.has('--list') || flags.has('--audit')) {
    return {
      list: flags.has('--list'),
      audit: flags.has('--audit'),
      dryRun: false,
      native: false,
      measure: false,
      live: false,
      built: false,
      release: false,
      layers: [...HEADLESS_LAYERS],
      selectedDomains: [],
      selectedJourneys: []
    }
  }

  const hasSelector = flags.has('--all') || Boolean(values['--domain'] || values['--tag'] || values['--journey'])
  if (!hasSelector) throw new Error('Select what to verify with --domain <id>, --tag <tag>, --journey <id>, or --all')

  if (flags.has('--live') && !flags.has('--native'))
    throw new Error('--live requires --native because live provider suites run in the real desktop app')

  // Validate layers.
  let layers
  if (values['--layer']) {
    layers = values['--layer']
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    if (!layers.length) throw new Error('--layer needs at least one layer name')
    for (const layer of layers) {
      if (!ALL_LAYERS.includes(layer)) throw new Error(`Unknown layer '${layer}'. Available: ${ALL_LAYERS.join(', ')}`)
    }
    if (layers.includes('native') && !flags.has('--native'))
      throw new Error('Layer "native" opens desktop windows (D-48); pass --native explicitly to confirm')
    if (layers.includes('measure') && !flags.has('--measure'))
      throw new Error('Layer "measure" opens desktop windows (D-48); pass --measure explicitly to confirm')
  } else {
    layers = [
      ...HEADLESS_LAYERS,
      // A selected journey is native work, planned for inspection by --dry-run even without --native.
      ...(flags.has('--native') || values['--journey'] ? ['native'] : []),
      ...(flags.has('--measure') ? ['measure'] : [])
    ]
  }

  const domainById = new Map(activeDomains.map((d) => [d.id, d]))
  const journeyById = new Map(activeJourneys.map((j) => [j.id, j]))
  const allTags = [...new Set(activeDomains.flatMap((d) => d.tags))]

  let selectedDomains = []
  if (flags.has('--all')) {
    selectedDomains = [...activeDomains]
  } else if (values['--domain']) {
    const ids = values['--domain']
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    if (!ids.length) throw new Error('--domain needs at least one domain id')
    selectedDomains = ids.map((id) => {
      const found = domainById.get(id)
      if (!found) throw new Error(`Unknown domain '${id}'. Available: ${activeDomains.map((d) => d.id).join(', ')}`)
      return found
    })
  } else if (values['--tag']) {
    if (!allTags.includes(values['--tag']))
      throw new Error(`Unknown tag '${values['--tag']}'. Available: ${allTags.join(', ')}`)
    selectedDomains = activeDomains.filter((d) => d.tags.includes(values['--tag']))
  }

  if (values['--tag'] && (flags.has('--all') || values['--domain'])) {
    if (!allTags.includes(values['--tag']))
      throw new Error(`Unknown tag '${values['--tag']}'. Available: ${allTags.join(', ')}`)
    selectedDomains = selectedDomains.filter((d) => d.tags.includes(values['--tag']))
  }

  let selectedJourneys = []
  if (values['--journey']) {
    const ids = values['--journey']
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)
    if (!ids.length) throw new Error('--journey needs at least one journey id')
    selectedJourneys = ids.map((id) => {
      const found = journeyById.get(id)
      if (!found) throw new Error(`Unknown journey '${id}'. Available: ${activeJourneys.map((j) => j.id).join(', ')}`)
      return found
    })
    // A layer filter without native leaves the journeys out (buildExecutionPlan), so they need no opt-in.
    if (layers.includes('native') && !flags.has('--native') && !flags.has('--dry-run'))
      throw new Error(
        'Holistic journeys run in the real desktop window (D-48); pass --native to run or --dry-run to inspect'
      )
  }

  if (!selectedDomains.length && !selectedJourneys.length)
    throw new Error('Selection matched zero enabled domains or journeys')

  return {
    list: false,
    audit: false,
    dryRun: flags.has('--dry-run'),
    native: flags.has('--native'),
    measure: flags.has('--measure'),
    live: flags.has('--live'),
    built: flags.has('--built'),
    release: flags.has('--release'),
    layers,
    selectedDomains,
    selectedJourneys
  }
}

/**
 * Expand a parsed selection into concrete, deduplicated, realistic commands with
 * explicit `evidenceTier` and `opensWindow` metadata.
 */
export function buildExecutionPlan(options) {
  const steps = []
  const seenKey = new Set()
  const addStep = (step) => {
    const key = `${step.layer}:${step.id}`
    if (seenKey.has(key)) return
    seenKey.add(key)
    steps.push(step)
  }

  const wantsLayer = (layer) => options.layers.includes(layer)

  if (wantsLayer('app')) {
    const files = [...new Set(options.selectedDomains.flatMap((d) => d.appTests ?? []))]
    if (files.length) {
      addStep({
        id: `app:${options.selectedDomains.map((d) => d.id).join('+')}`,
        layer: 'app',
        domains: options.selectedDomains.filter((d) => (d.appTests ?? []).length).map((d) => d.id),
        evidenceTier: 'logic',
        opensWindow: false,
        command: process.execPath,
        args: ['--import', './tests/runaway-guard.mjs', '--test', '--test-concurrency=1', ...files],
        cwd: '.',
        description: `${files.length} app logic test file(s)`
      })
    }
  }

  if (wantsLayer('component')) {
    const files = [...new Set(options.selectedDomains.flatMap((d) => d.componentTests ?? []))]
    if (files.length) {
      const desktopRelative = files.map((file) => file.replace(/^apps\/desktop\//, ''))
      addStep({
        id: `component:${options.selectedDomains.map((d) => d.id).join('+')}`,
        layer: 'component',
        domains: options.selectedDomains.filter((d) => (d.componentTests ?? []).length).map((d) => d.id),
        evidenceTier: 'component',
        opensWindow: false,
        command: 'pnpm',
        args: [
          '--dir',
          'apps/desktop',
          'exec',
          'tsx',
          '--tsconfig',
          'tsconfig.app.json',
          '--max-old-space-size=1024',
          '--import',
          '../../tests/runaway-guard.mjs',
          '--test',
          '--test-concurrency=1',
          '--test-timeout=30000',
          '--test-force-exit',
          ...desktopRelative
        ],
        cwd: '.',
        description: `${files.length} React component test file(s)`
      })
    }
  }

  if (wantsLayer('tooling')) {
    const files = [...new Set(options.selectedDomains.flatMap((d) => d.toolingTests ?? []))]
    if (files.length) {
      addStep({
        id: `tooling:${options.selectedDomains.map((d) => d.id).join('+')}`,
        layer: 'tooling',
        domains: options.selectedDomains.filter((d) => (d.toolingTests ?? []).length).map((d) => d.id),
        evidenceTier: 'tooling',
        opensWindow: false,
        command: process.execPath,
        args: ['--import', './tests/runaway-guard.mjs', '--test', '--test-concurrency=1', ...files],
        cwd: '.',
        description: `${files.length} tooling & integrity test file(s)`
      })
    }
  }

  if (wantsLayer('engine')) {
    const suites = [...new Set(options.selectedDomains.flatMap((d) => d.engineSuites ?? []))]
    for (const suite of suites) {
      addStep({
        id: `engine:${suite}`,
        layer: 'engine',
        domains: options.selectedDomains.filter((d) => (d.engineSuites ?? []).includes(suite)).map((d) => d.id),
        evidenceTier: 'engine',
        opensWindow: false,
        command: 'pnpm',
        args: ['test:engine', '--suite', suite],
        cwd: '.',
        description: `Rust engine/adapter suite ${suite}`
      })
    }
  }

  if (wantsLayer('native') && options.native) {
    const buildFlags = [...(options.built ? ['--built'] : []), ...(options.release ? ['--release'] : [])]
    for (const domain of options.selectedDomains) {
      for (const entry of domain.nativeCases ?? []) {
        if (entry.live && !options.live) continue
        addStep({
          id: `native:${entry.id}`,
          layer: 'native',
          domains: [domain.id],
          evidenceTier: entry.evidenceTier,
          opensWindow: true,
          command: 'pnpm',
          args: ['test:native', ...buildFlags, ...entry.args],
          cwd: '.',
          description: entry.description
        })
      }
    }
  }

  // A journey opens windows, so it is a native step and obeys a layer filter like one.
  for (const journey of wantsLayer('native') ? options.selectedJourneys : []) {
    const buildFlags = [...(options.built ? ['--built'] : []), ...(options.release ? ['--release'] : [])]
    addStep({
      id: `journey:${journey.id}`,
      layer: 'native',
      domains: journey.domainsCovered,
      evidenceTier: journey.evidenceTier,
      opensWindow: true,
      command: 'pnpm',
      args: ['test:native', ...buildFlags, '--holistic', '--case', journey.id],
      cwd: '.',
      description: `Holistic journey: ${journey.title}`
    })
  }

  if (wantsLayer('measure') && options.measure) {
    const cases = [...new Set(options.selectedDomains.flatMap((d) => d.measureCases ?? []))]
    if (cases.length) {
      addStep({
        id: `measure:${cases.join(',')}`,
        layer: 'measure',
        domains: options.selectedDomains.filter((d) => (d.measureCases ?? []).length).map((d) => d.id),
        evidenceTier: 'native-measure',
        opensWindow: true,
        command: 'pnpm',
        args: ['native:matrix', '--case', cases.join(',')],
        cwd: '.',
        description: `${cases.length} performance matrix case(s)`
      })
    }
  }

  return steps
}

/**
 * Anti-manipulation syntax forbidden inside holistic journey/step scripts.
 * Holistic scripts must drive real visible controls and assert real outcomes —
 * never use test bypass hooks or inject markup. The scripts are parsed, so a
 * comment or string that merely mentions such code is not a violation.
 */
const FORBIDDEN_HOLISTIC_SYNTAX = [
  {
    selector:
      'Identifier[name="__BYTEBITE_CODE_TEST_BYPASS__"], MemberExpression[computed=true][property.value="__BYTEBITE_CODE_TEST_BYPASS__"]',
    message: 'must never use test-only bypass hooks'
  },
  {
    selector:
      'AssignmentExpression > MemberExpression.left:matches([computed=false][property.name="innerHTML"], [computed=true][property.value="innerHTML"])',
    message: 'must never inject fake DOM markup to satisfy assertions'
  }
]
const holisticLinter = new Linter({ configType: 'flat' })
const holisticConfig = [
  {
    languageOptions: { ecmaVersion: 'latest', sourceType: 'module' },
    rules: { 'no-restricted-syntax': ['error', ...FORBIDDEN_HOLISTIC_SYNTAX] }
  }
]
/** Each anti-manipulation violation in a holistic script (named relative to the root), or why it could not be parsed. */
const holisticViolations = (source, filename) => [
  ...new Set(
    holisticLinter
      .verify(source, holisticConfig, { filename })
      .map((message) => (message.fatal ? `could not be parsed: ${message.message}` : message.message))
  )
]

const listMatchingFiles = (dir, suffix) => {
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith(suffix))
    .map((name) => join(dir, name))
    .sort()
}

/**
 * Verify manifest truthfulness, file coverage, and anti-manipulation invariants.
 * Returns `{ ok, errors, warnings, stats }`.
 */
export function auditDomainManifest({
  root = resolve('.'),
  domains = DOMAINS,
  journeys = HOLISTIC_JOURNEYS,
  matrixCases = MATRIX_CASES
} = {}) {
  const errors = []
  const warnings = []

  const domainIds = new Set()
  const matrixIds = new Set(matrixCases.map((c) => c.id))
  const registeredApp = new Set()
  const registeredComponent = new Set()
  const registeredTooling = new Set()

  for (const domain of domains) {
    if (!domain.id || !/^[a-z0-9-]+$/.test(domain.id)) errors.push(`Invalid domain id '${domain.id}'`)
    if (domainIds.has(domain.id)) errors.push(`Duplicate domain id '${domain.id}'`)
    domainIds.add(domain.id)

    if (domain.spec && !existsSync(join(root, domain.spec)))
      errors.push(`Domain '${domain.id}' points to missing spec '${domain.spec}'`)

    for (const file of domain.appTests ?? []) {
      registeredApp.add(file)
      if (!existsSync(join(root, file))) errors.push(`Domain '${domain.id}' points to missing app test '${file}'`)
    }
    for (const file of domain.componentTests ?? []) {
      registeredComponent.add(file)
      if (!existsSync(join(root, file))) errors.push(`Domain '${domain.id}' points to missing component test '${file}'`)
    }
    for (const file of domain.toolingTests ?? []) {
      registeredTooling.add(file)
      if (!existsSync(join(root, file))) errors.push(`Domain '${domain.id}' points to missing tooling test '${file}'`)
    }

    for (const nativeCase of domain.nativeCases ?? []) {
      if (!EVIDENCE_TIERS[nativeCase.evidenceTier]) {
        errors.push(
          `Domain '${domain.id}' native case '${nativeCase.id}' has unknown evidenceTier '${nativeCase.evidenceTier}'`
        )
      }
      // Anti-manipulation check: walking-skeleton fake-provider cases can NEVER claim scripted/live product-adapter evidence.
      const isFakeAdapterCase = (nativeCase.args ?? []).some((arg) => /^(A[25]|composer-finishing)$/.test(arg))
      if (isFakeAdapterCase && nativeCase.evidenceTier !== 'native-test-adapter') {
        errors.push(
          `Domain '${domain.id}' native case '${nativeCase.id}' runs the fake test adapter and MUST declare evidenceTier='native-test-adapter'`
        )
      }
      // Live cases must explicitly mark `live: true` so they never execute unexpectedly.
      const hasLiveFlag = (nativeCase.args ?? []).includes('--live')
      if (hasLiveFlag && !nativeCase.live) {
        errors.push(`Domain '${domain.id}' native case '${nativeCase.id}' passes --live and MUST set live: true`)
      }
    }

    for (const measureId of domain.measureCases ?? []) {
      if (!matrixIds.has(measureId))
        errors.push(`Domain '${domain.id}' references unknown measure-matrix case '${measureId}'`)
    }
  }

  // Check for orphan test files on disk that were never registered in any domain.
  const checkOrphans = (dir, suffix, registered, label) => {
    for (const abs of listMatchingFiles(join(root, dir), suffix)) {
      const rel = relative(root, abs).replaceAll('\\', '/')
      if (!registered.has(rel)) {
        errors.push(`Unregistered ${label} test file '${rel}' — add it to a domain in tests/domain-manifest.mjs`)
      }
    }
  }
  checkOrphans('tests/app', '.test.mjs', registeredApp, 'app')
  checkOrphans('apps/desktop/tests', '.test.tsx', registeredComponent, 'component')
  checkOrphans('tests/tooling', '.test.mjs', registeredTooling, 'tooling')

  // Validate holistic journeys and scan holistic step modules for anti-manipulation violations.
  const journeyIds = new Set()
  for (const journey of journeys) {
    if (journeyIds.has(journey.id)) errors.push(`Duplicate journey id '${journey.id}'`)
    journeyIds.add(journey.id)
    if (!EVIDENCE_TIERS[journey.evidenceTier])
      errors.push(`Journey '${journey.id}' has unknown evidenceTier '${journey.evidenceTier}'`)
    for (const covered of journey.domainsCovered ?? []) {
      if (!domainIds.has(covered)) errors.push(`Journey '${journey.id}' references unknown domain '${covered}'`)
    }
    const entryPath = join(root, journey.entry)
    if (!existsSync(entryPath)) {
      errors.push(`Journey '${journey.id}' entry file missing: '${journey.entry}'`)
    } else {
      for (const reason of holisticViolations(readFileSync(entryPath, 'utf8'), journey.entry))
        errors.push(`Journey '${journey.id}' (${journey.entry}) ${reason}`)
    }
  }

  for (const stepFile of listMatchingFiles(join(root, 'tests/native/steps'), '.mjs')) {
    const rel = relative(root, stepFile).replaceAll('\\', '/')
    for (const reason of holisticViolations(readFileSync(stepFile, 'utf8'), rel))
      errors.push(`Step module '${rel}' ${reason}`)
  }

  return {
    ok: errors.length === 0,
    errors,
    warnings,
    stats: {
      domains: domains.length,
      journeys: journeys.length,
      appTests: registeredApp.size,
      componentTests: registeredComponent.size,
      toolingTests: registeredTooling.size
    }
  }
}

/**
 * Format a truthful Markdown summary of a completed `pnpm test:suite` run,
 * separating evidence tiers and highlighting skipped/windowed gaps plainly.
 */
export function formatSuiteReport(summary) {
  const lines = [
    '# Domain & Holistic Test Suite Report',
    '',
    `- **Created:** ${summary.createdAt}`,
    `- **Overall status:** ${summary.status.toUpperCase()}`,
    `- **Commit:** \`${summary.source?.commit?.slice(0, 8) ?? 'unknown'}\` (uncommitted files: ${summary.source?.uncommittedFiles ?? '?'})`,
    `- **Source changed during run:** ${summary.sourceChangedDuringRun ? 'YES (WARNING: tree moved mid-run)' : 'no'}`,
    `- **Domains selected:** ${summary.selection.domains.join(', ') || 'none'}`,
    `- **Holistic journeys selected:** ${summary.selection.journeys.join(', ') || 'none'}`,
    `- **Layers executed:** ${summary.selection.layers.join(', ')}`,
    '',
    '## Step Results by Evidence Tier',
    '',
    '| Step | Layer | Evidence Tier | Status | Duration | Description |',
    '| --- | --- | --- | --- | --- | --- |'
  ]

  for (const step of summary.steps) {
    const secs = Number.isFinite(step.durationMs) ? `${(step.durationMs / 1000).toFixed(1)}s` : '-'
    lines.push(
      `| \`${step.id}\` | ${step.layer} | \`${step.evidenceTier}\` | ${step.status} | ${secs} | ${step.description} |`
    )
  }

  if (summary.notExecutedLayers?.length) {
    lines.push(
      '',
      '## Not Executed (Explicit Opt-In Required)',
      '',
      ...summary.notExecutedLayers.map((note) => `- ${note}`)
    )
  }

  return `${lines.join('\n')}\n`
}
