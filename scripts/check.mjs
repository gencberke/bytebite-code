import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { homedir } from 'node:os'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { NATIVE_STEP, overallStatus, stepStatus, summaryLine } from './check-outcome.mjs'

// Every step runs even after an earlier one fails, so one broken check never
// hides the state of the others. The command still exits nonzero on any failure.
const steps = [
  ['documentation', 'pnpm', ['docs:check']],
  ['rust-boundaries', 'pnpm', ['check:rust-boundaries']],
  ['tooling-tests', 'pnpm', ['test:tooling']],
  ['rust-format', 'cargo', ['fmt', '--all', '--check']],
  ['ui-format', 'pnpm', ['format:check']],
  ['rust-lint', 'cargo', ['clippy', '--workspace', '--all-targets', '--all-features', '--', '-D', 'warnings']],
  ['normal-host', 'cargo', ['check', '-p', 'sphyrna-desktop', '--no-default-features']],
  ['ui-typecheck', 'pnpm', ['--dir', 'apps/desktop', 'typecheck']],
  ['ui-lint', 'pnpm', ['lint']],
  ['ui-system', 'pnpm', ['check:ui']],
  ['contracts', 'cargo', ['run', '-p', 'sphyrna-contracts', '--bin', 'generate-contracts', '--', '--check']],
  ['app-tests', 'pnpm', ['test:app']],
  ['ui-component-tests', 'pnpm', ['--dir', 'apps/desktop', 'test']],
  ['engine-integration', 'pnpm', ['test:engine']],
  ['detail-stream-cost', 'node', ['tests/session-detail-cost.mjs']],
  [NATIVE_STEP, 'pnpm', ['test:native']]
]
const unknown = process.argv.slice(2).filter((argument) => argument !== '--quick')
if (unknown.length) {
  console.error(`Unknown option: ${unknown.join(' ')}\nUsage: pnpm check [--quick]`)
  process.exit(2)
}
// --quick leaves out the native app run: it takes minutes, needs the desktop
// and two runs cannot overlap. A quick pass is not a full pass.
const quick = process.argv.includes('--quick')
const selected = quick ? steps.filter(([name]) => name !== NATIVE_STEP) : steps

const env = { ...process.env, PATH: `${homedir()}/.cargo/bin:${process.env.PATH}` }
const git = (...args) => spawnSync('git', args, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 }).stdout ?? ''
// Identifies the exact tree a result describes: the commit, tracked changes and
// the content of untracked files. Read again after the run, because another
// session may edit this shared checkout while the checks are running.
const identity = () => {
  const changes = git('status', '--porcelain')
  const hash = createHash('sha256')
    .update(changes)
    .update(git('diff', '--binary', '--no-ext-diff', '--no-textconv', 'HEAD'))
  for (const path of git('ls-files', '--others', '--exclude-standard', '-z').split('\0').filter(Boolean)) {
    hash.update(path)
    try {
      hash.update(readFileSync(path))
    } catch {
      // Removed between the listing and the read; the listing already differs.
    }
  }
  return {
    commit: git('rev-parse', 'HEAD').trim(),
    uncommittedFiles: changes.split('\n').filter(Boolean).length,
    uncommittedSha256: hash.digest('hex')
  }
}
const source = identity()
const startedAt = new Date().toISOString()
const output = resolve('artifacts/check', startedAt.replaceAll(':', '-'))
mkdirSync(output, { recursive: true })
const results = []
const record = (finished) => {
  const after = finished ? identity() : source
  const summary = {
    scope: quick ? 'quick' : 'full',
    status: finished ? overallStatus(results) : 'running',
    startedAt,
    source,
    // True when the tree changed under the run: the result then describes neither tree exactly.
    sourceChangedDuringRun: after.uncommittedSha256 !== source.uncommittedSha256 || after.commit !== source.commit,
    steps: results,
    notRun: selected.slice(results.length).map(([name]) => name),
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
  const result = spawnSync(command, args, { env, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 })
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
console.log(`\n${summaryLine(results, quick)}`)
for (const reason of results.flatMap((result) => result.needsPerson ?? [])) console.log(`Needs a person: ${reason}`)
if (summary.sourceChangedDuringRun)
  console.log('Warning: files changed while the checks ran; this result does not describe one exact tree.')
console.log(`Evidence: ${output}`)
process.exit(summary.status === 'failed' ? 1 : 0)
