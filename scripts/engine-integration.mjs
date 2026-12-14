import { spawnSync } from 'node:child_process'
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { basename, dirname, join, resolve } from 'node:path'
import { stageProcesses, cleanupStage, preserveFixtures } from './process-staging.mjs'
import { environmentWith, executableName, runTool, temporaryEnvironment, toolEnvironment } from './toolchain.mjs'
import {
  engineTestPackages,
  engineTestUsage,
  parseEngineSelection,
  resolveEngineSuite,
  listedEngineTests,
  selectEngineTest
} from './engine-test-selection.mjs'

const selection = parseEngineSelection(process.argv.slice(2))
if (selection.help) {
  console.log(engineTestUsage)
  process.exit(0)
}
const env = toolEnvironment()
const metadata = runTool('cargo', ['metadata', '--no-deps', '--format-version', '1'], {
  env,
  encoding: 'utf8',
  maxBuffer: 32 * 1024 * 1024
})
if (metadata.error || metadata.status !== 0)
  throw new Error(`Cargo metadata failed: ${metadata.error ?? metadata.stderr}`)
const packages = JSON.parse(metadata.stdout).packages
const suite = resolveEngineSuite(packages, selection.suite)
const packageArgs = (suite ? [suite.package] : engineTestPackages).flatMap((name) => ['-p', name])
const targetArgs = !suite
  ? []
  : suite.target.kind.includes('lib')
    ? ['--lib']
    : [suite.target.kind.includes('test') ? '--test' : '--bin', suite.target.name]
// Diagnostics belong only to the engine and selected packages that test it.
const engineDiagnostics =
  !suite ||
  suite.package === 'sphyrna-engine' ||
  packages.find((pkg) => pkg.name === suite.package).dependencies.some((dep) => dep.name === 'sphyrna-engine')
// Measurement targets (GEN-62) need the engine's and their own package's `measure`
// feature. They compile apart, so every other suite keeps the production feature set.
const measured = (target) => target.kind.includes('test') && !!target['required-features']?.includes('measure')
const measureFeatures = (name) =>
  [
    'sphyrna-engine/diagnostics',
    'sphyrna-engine/measure',
    ...(name === 'sphyrna-engine' ? [] : [`${name}/measure`])
  ].join(',')
const featureArgs =
  suite && measured(suite.target)
    ? ['--features', measureFeatures(suite.package)]
    : engineDiagnostics
      ? ['--features', 'sphyrna-engine/diagnostics']
      : []
const build = runTool(
  'cargo',
  ['build', '-p', 'sphyrna-provider-test-support', '-p', 'sphyrna-codex', '-p', 'sphyrna-runtime', '--bins'],
  { stdio: 'inherit', env }
)
if (build.status !== 0) process.exit(build.status ?? 1)
const packageNames = new Map(packages.map((pkg) => [pkg.id, pkg.name]))
function compile(args) {
  const compiled = runTool('cargo', ['test', ...args, '--no-run', '--message-format=json'], {
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    env
  })
  process.stderr.write(compiled.stderr ?? '')
  if (compiled.status !== 0) process.exit(compiled.status ?? 1)
  return compiled.stdout
    .split('\n')
    .filter(Boolean)
    .map((line) => JSON.parse(line))
    .filter((artifact) => artifact.reason === 'compiler-artifact' && artifact.profile.test && artifact.executable)
    .map((artifact) => ({ ...artifact, id: `${packageNames.get(artifact.package_id)}::${artifact.target.name}` }))
}
const artifacts = compile([...packageArgs, ...targetArgs, ...featureArgs])
if (!suite)
  for (const pkg of packages.filter((entry) => engineTestPackages.includes(entry.name))) {
    const targets = pkg.targets.filter(measured).flatMap((target) => ['--test', target.name])
    if (targets.length)
      artifacts.push(...compile(['-p', pkg.name, ...targets, '--features', measureFeatures(pkg.name)]))
  }
if (!artifacts.length) throw new Error('Cargo produced no executable tests')
const stage = await stageProcesses([
  ...artifacts.map((artifact) => artifact.executable),
  ...[
    'sphyrna-fake-provider',
    'bytebite-code-launcher',
    'sphyrna-scripted-codex',
    'sphyrna-scripted-claude',
    'sphyrna-scripted-antigravity',
    'sphyrna-scripted-opencode'
  ].map((name) => resolve('target/debug', executableName(name)))
])
const output = resolve('artifacts/engine', new Date().toISOString().replaceAll(':', '-'))
const logs = join(stage.root, 'output')
let status = 0
let failure
const results = []
try {
  await mkdir(logs)
  await mkdir(output, { recursive: true })
  await writeFile(join(logs, 'staging.json'), JSON.stringify(stage, null, 2))
  await writeFile(join(logs, 'selection.json'), JSON.stringify({ requested: selection, suites: [] }, null, 2))
  let selected = artifacts.map((artifact) => ({ ...artifact, tests: [] }))
  if (selection.test || suite) {
    selected = selected.map((artifact) => {
      const listing = spawnSync(join(stage.bin, basename(artifact.executable)), ['--list', '--format', 'terse'], {
        cwd: stage.root,
        env,
        encoding: 'utf8',
        maxBuffer: 32 * 1024 * 1024
      })
      if (listing.error || listing.status !== 0)
        throw new Error(`Cannot list ${artifact.id}: ${listing.error ?? listing.stderr}`)
      return { ...artifact, tests: listedEngineTests(listing.stdout) }
    })
    if (selection.test) selected = [selectEngineTest(selected, selection.test)]
    if (!selected.some((artifact) => artifact.tests.length))
      throw new Error('Selected engine suite has no runnable tests')
  }
  await writeFile(
    join(logs, 'selection.json'),
    JSON.stringify(
      { requested: selection, suites: selected.map(({ id, test, tests }) => ({ id, test, tests })) },
      null,
      2
    )
  )
  for (const artifact of selected) {
    const executable = join(stage.bin, basename(artifact.executable))
    const args = [
      ...(artifact.test ? [artifact.test, '--exact'] : []),
      '--nocapture',
      // These suites start one owned provider process per test.
      ...(['sphyrna-claude', 'sphyrna-antigravity', 'sphyrna-opencode'].includes(
        basename(dirname(artifact.manifest_path))
      )
        ? ['--test-threads=1']
        : [])
    ]
    console.log(`Running ${artifact.id}${artifact.test ? ` --test ${artifact.test}` : ''}`)
    const result = spawnSync(executable, args, {
      cwd: stage.root,
      env: environmentWith(env, {
        ...temporaryEnvironment(stage.temporary),
        SPHYRNA_FAKE_PROVIDER: join(stage.bin, executableName('sphyrna-fake-provider')),
        SPHYRNA_TEST_CLAUDE: join(stage.bin, executableName('sphyrna-scripted-claude')),
        SPHYRNA_TEST_ANTIGRAVITY: join(stage.bin, executableName('sphyrna-scripted-antigravity')),
        SPHYRNA_TEST_OPENCODE: join(stage.bin, executableName('sphyrna-scripted-opencode'))
      }),
      encoding: 'utf8',
      maxBuffer: 32 * 1024 * 1024
    })
    const log = `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`
    await writeFile(join(logs, `${basename(artifact.executable)}.log`), log)
    process.stdout.write(log)
    results.push({
      suite: artifact.id,
      test: artifact.test,
      executable,
      status: result.status === 0 ? 'passed' : 'failed',
      exitCode: result.status
    })
    // Keep going: one failing suite must not hide the state of the others.
    if (result.status !== 0) status = result.status ?? 1
  }
  // A selector runs exactly its requested scope. The unchanged aggregate also checks docs.
  if (!suite && !selection.test) {
    const result = runTool('cargo', ['test', '--doc', ...packageArgs], {
      env,
      encoding: 'utf8',
      maxBuffer: 32 * 1024 * 1024
    })
    const log = `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`
    await writeFile(join(logs, 'doc-tests.log'), log)
    process.stdout.write(log)
    results.push({ suite: 'doc-tests', status: result.status === 0 ? 'passed' : 'failed', exitCode: result.status })
    if (result.status !== 0) status = result.status ?? 1
  }
} catch (error) {
  failure = error
  status = 1
  results.push({ status: 'failed', error: String(error) })
} finally {
  try {
    await writeFile(join(logs, 'results.json'), JSON.stringify(results, null, 2))
    await cp(logs, output, { recursive: true })
    await preserveFixtures(stage, join(output, 'fixtures'))
  } finally {
    try {
      await cleanupStage(stage)
      await writeFile(
        join(output, 'staging-cleanup.json'),
        JSON.stringify({ root: stage.root, removed: true }, null, 2)
      )
    } catch (cleanupError) {
      console.error('Engine staging cleanup failed', cleanupError)
      throw cleanupError
    }
  }
}
if (failure) console.error(failure.message)
const failedSuites = results.filter((result) => result.status !== 'passed').map((result) => result.suite ?? 'runner')
if (failedSuites.length) console.error(`Failed: ${failedSuites.join(', ')}`)
console.log(`Engine integration ${status === 0 ? 'passed' : 'failed'}. Evidence: ${output}`)
process.exit(status)
