import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { NATIVE_STEP, overallStatus, stepStatus, summaryLine } from './check-outcome.mjs'
import { fileChecks, selectSteps } from './check-selection.mjs'
import { fixtureImpact } from './fixture-impact.mjs'
import { MANUAL_FLOWS } from './manual-flows.mjs'
import { releaseSelection } from './release-checks.mjs'
import { changedPaths, sourceChanged, sourceIdentity } from './source-identity.mjs'
import { runTool, toolEnvironment } from './toolchain.mjs'

// Every step runs even after an earlier one fails, so one broken check never
// hides the state of the others. The command still exits nonzero on any failure.
const steps = [
  ['documentation', 'pnpm', ['docs:check']],
  ['rust-boundaries', 'pnpm', ['check:rust-boundaries']],
  ['tooling-tests', 'pnpm', ['test:tooling']],
  ['rust-format', 'cargo', ['fmt', '--all', '--check']],
  ['ui-format', 'pnpm', ['format:check']],
  [
    'rust-lint',
    'cargo',
    ['clippy', '--workspace', '--all-targets', '--all-features', '--keep-going', '--', '-D', 'warnings']
  ],
  ['normal-host', 'cargo', ['check', '-p', 'bytebite-code-desktop', '--no-default-features']],
  ['ui-typecheck', 'pnpm', ['--dir', 'apps/desktop', 'typecheck']],
  ['ui-lint', 'pnpm', ['lint']],
  ['ui-system', 'pnpm', ['check:ui']],
  ['contracts', 'cargo', ['run', '-p', 'bytebite-code-contracts', '--bin', 'generate-contracts', '--', '--check']],
  ['app-tests', 'pnpm', ['test:app']],
  ['ui-component-tests', 'pnpm', ['--dir', 'apps/desktop', 'test']],
  ['engine-integration', 'pnpm', ['test:engine']],
  ['detail-stream-cost', 'node', ['tests/session-detail-cost.mjs']],
  [NATIVE_STEP, 'pnpm', ['test:native']]
]
const args = process.argv.slice(2)
const groups = args.filter((arg) => arg.startsWith('--release-group='))
const unknown = args.filter((arg) => !['--quick', '--all', '--dry-run', ...groups].includes(arg))
if (unknown.length) {
  console.error(`Unknown option: ${unknown.join(' ')}\nUsage: pnpm check [--quick [--all]] [--dry-run]`)
  process.exit(2)
}
// --quick leaves out the native app run: it takes minutes, needs the desktop
// and two runs cannot overlap. A quick pass is not a full pass.
const quick = args.includes('--quick')
if (args.includes('--all') && !quick) {
  console.error('--all requires --quick. Use pnpm check --quick --all to run all non-window checks.')
  process.exit(2)
}
if (groups.length && (!quick || groups.length !== 1 || args.includes('--all'))) {
  console.error('Use --quick with one --release-group=<group> and without --all.')
  process.exit(2)
}
const group = groups[0]?.slice('--release-group='.length)
const available = quick ? steps.filter(([name]) => name !== NATIVE_STEP) : steps
const changes = quick && !args.includes('--all') && !groups.length ? changedPaths() : null
const names = available.map(([name]) => name)
const selection = changes
  ? selectSteps(names, changes.paths)
  : group !== undefined
    ? releaseSelection(names, group)
    : { run: names, skipped: [] }
const selected = available.filter(([name]) => selection.run.includes(name))
let previewReview
if (changes) {
  if (!changes.paths.length) {
    console.log('No changed paths. No checks run.')
    process.exit(0)
  }
  console.log(`Selecting checks for ${changes.paths.length} ${changes.staged ? 'staged' : 'working tree'} paths`)
  selected.push(...fileChecks(changes.paths, changes.staged))
  try {
    previewReview = fixtureImpact(changes.paths)
    if (previewReview?.removed.length)
      console.warn('Removed previews (check callers): ' + previewReview.removed.join(', '))
    if (previewReview?.ids.length) {
      const ids = previewReview.ids
      console.log(
        `Review ${ids.length} affected preview(s): ${ids.length > 4 ? 'pnpm fixtures:affected' : ids.join(', ')}`
      )
    } else if (changes.paths.some((path) => path.startsWith('apps/desktop/src/screens/'))) {
      console.log('Check the running app. No matching gallery previews for these screen changes.')
    }
  } catch (error) {
    previewReview = { error: error.message }
    console.warn('Preview impact unknown: ' + error.message)
  }
}
if (args.includes('--dry-run')) {
  for (const [name, command, args] of selected) console.log(`${name}: ${command} ${args.join(' ')}`)
  process.exit(0)
}

// TypeScript 7 uses Go's scheduler. Leave capacity for the desktop during a commit.
const env = toolEnvironment(changes && !process.env.GOMAXPROCS ? { GOMAXPROCS: '2' } : {})
const source = sourceIdentity()
const startedAt = new Date().toISOString()
const output = resolve('artifacts/check', startedAt.replaceAll(':', '-'))
mkdirSync(output, { recursive: true })
const results = []
const record = (finished) => {
  const after = finished ? sourceIdentity() : source
  const summary = {
    scope: quick ? 'quick' : 'full',
    status: finished ? overallStatus(results) : 'running',
    startedAt,
    source,
    // True when the tree changed under the run: the result then describes neither tree exactly.
    sourceChangedDuringRun: sourceChanged(source, after),
    steps: results,
    // Record the selection separately from the identity of the working tree used to run it.
    changes,
    previewReview,
    skipped: selection.skipped,
    notRun: selected.slice(results.length).map(([name]) => name),
    manualFlows: MANUAL_FLOWS,
    evidence: output
  }
  writeFileSync(resolve(output, 'results.json'), JSON.stringify(summary, null, 2))
  // A quick run never replaces the record of the last full run.
  if (finished)
    writeFileSync(
      resolve('artifacts/check', quick ? 'latest-quick.json' : 'latest.json'),
      JSON.stringify(summary, null, 2)
    )
  return summary
}
// The native runner exits 3 when its only shortfall is physical input.
const nativeUnverified = () => {
  try {
    const run = readFileSync(resolve('artifacts/native/latest-run.txt'), 'utf8').trim()
    const recorded = JSON.parse(readFileSync(resolve(run, 'results.json'), 'utf8'))
    return (recorded.suites ?? []).filter((suite) => suite.status === 'unverified').map((suite) => suite.error)
  } catch {
    return ['see the native run log']
  }
}
for (const [name, command, args] of selected) {
  console.log(`Checking ${name}`)
  const started = Date.now()
  const result = runTool(command, args, { env, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
  writeFileSync(resolve(output, `${name}.log`), `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`)
  const status = stepStatus(name, result.status)
  const needsPerson = status === 'needs a person'
  results.push({
    name,
    status,
    exitCode: result.status,
    seconds: Math.round((Date.now() - started) / 1000),
    ...(needsPerson ? { needsPerson: nativeUnverified() } : {})
  })
  record(false)
  if (status === 'failed') console.error(`  ${name} failed: ${resolve(output, `${name}.log`)}`)
}
const summary = record(true)
console.log(
  `\n${quick ? 'Quick' : 'Full'} check on ${source.commit.slice(0, 7)} with ${source.uncommittedFiles} uncommitted files`
)
for (const result of results)
  console.log(`  ${result.status.padEnd(14)} ${String(result.seconds).padStart(4)}s  ${result.name}`)
if (changes) console.log('  Verify affected behavior separately if the checks above do not cover it.')
console.log(`\n${summaryLine(results, quick, selection.skipped)}`)
for (const reason of results.flatMap((result) => result.needsPerson ?? [])) console.log(`Needs a person: ${reason}`)
if (!changes) {
  console.log('\nNo automatic check covers these; a person does:')
  for (const flow of MANUAL_FLOWS) console.log(`  - ${flow}`)
}
if (summary.sourceChangedDuringRun)
  console.log('Warning: files changed while the checks ran; this result does not describe one exact tree.')
console.log(`Evidence: ${output}`)
process.exit(summary.status === 'failed' ? 1 : 0)
