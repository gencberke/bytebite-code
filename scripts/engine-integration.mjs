import { spawnSync } from 'node:child_process'
import { homedir } from 'node:os'
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { basename, join, resolve } from 'node:path'
import { stageProcesses, cleanupStage, preserveFixtures } from './process-staging.mjs'

const env = { ...process.env, PATH: `${homedir()}/.cargo/bin:${process.env.PATH}` }
const build = spawnSync(
  'cargo',
  ['build', '-p', 'sphyrna-provider-test-support', '-p', 'sphyrna-codex', '-p', 'sphyrna-runtime', '--bins'],
  {
    stdio: 'inherit',
    env
  }
)
if (build.status !== 0) process.exit(build.status ?? 1)
const compiled = spawnSync(
  'cargo',
  [
    'test',
    '-p',
    'sphyrna-engine',
    '-p',
    'sphyrna-contracts',
    '-p',
    'sphyrna-codex',
    '-p',
    'sphyrna-claude',
    '-p',
    'sphyrna-runtime',
    '-p',
    'sphyrna-provider-test-support',
    '--features',
    'sphyrna-engine/diagnostics',
    '--no-run',
    '--message-format=json'
  ],
  { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, env }
)
process.stderr.write(compiled.stderr ?? '')
if (compiled.status !== 0) process.exit(compiled.status ?? 1)
const artifacts = compiled.stdout
  .split('\n')
  .filter(Boolean)
  .map((line) => JSON.parse(line))
  .filter((artifact) => artifact.reason === 'compiler-artifact' && artifact.profile.test && artifact.executable)
const tests = artifacts.map((artifact) => artifact.executable)
// Claude fixtures launch several owned checks per case; bound launchd pressure.
const serialTests = new Set(
  artifacts
    .filter((artifact) => artifact.manifest_path.endsWith('/sphyrna-claude/Cargo.toml'))
    .map((artifact) => artifact.executable)
)
if (!tests.length) throw new Error('Cargo produced no executable tests')
const stage = await stageProcesses([
  ...tests,
  ...['sphyrna-fake-provider', 'sphyrna-runtime-launcher', 'sphyrna-scripted-codex', 'sphyrna-scripted-claude'].map(
    (name) => resolve('target/debug', name)
  )
])
const output = resolve('artifacts/engine', new Date().toISOString().replaceAll(':', '-'))
const logs = join(stage.root, 'output')
let status = 0
let failure
try {
  await mkdir(logs)
  await mkdir(output, { recursive: true })
  await writeFile(join(logs, 'staging.json'), JSON.stringify(stage, null, 2))
  const results = []
  for (const test of tests) {
    const executable = join(stage.bin, basename(test))
    const result = spawnSync(executable, ['--nocapture', ...(serialTests.has(test) ? ['--test-threads=1'] : [])], {
      cwd: stage.root,
      env: {
        ...env,
        TMPDIR: `${stage.temporary}/`,
        SPHYRNA_FAKE_PROVIDER: join(stage.bin, 'sphyrna-fake-provider'),
        SPHYRNA_TEST_CLAUDE: join(stage.bin, 'sphyrna-scripted-claude')
      },
      encoding: 'utf8',
      maxBuffer: 32 * 1024 * 1024
    })
    const log = `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`
    await writeFile(join(logs, `${basename(test)}.log`), log)
    process.stdout.write(log)
    results.push({ executable, status: result.status === 0 ? 'passed' : 'failed', exitCode: result.status })
    if (result.status !== 0) {
      status = result.status ?? 1
      break
    }
  }
  if (status === 0) {
    const result = spawnSync(
      'cargo',
      [
        'test',
        '--doc',
        '-p',
        'sphyrna-engine',
        '-p',
        'sphyrna-contracts',
        '-p',
        'sphyrna-codex',
        '-p',
        'sphyrna-claude',
        '-p',
        'sphyrna-runtime',
        '-p',
        'sphyrna-provider-test-support'
      ],
      {
        env,
        encoding: 'utf8',
        maxBuffer: 32 * 1024 * 1024
      }
    )
    const log = `${result.stdout ?? ''}${result.stderr ?? ''}${result.error ?? ''}`
    await writeFile(join(logs, 'doc-tests.log'), log)
    process.stdout.write(log)
    results.push({ suite: 'doc-tests', status: result.status === 0 ? 'passed' : 'failed', exitCode: result.status })
    status = result.status ?? 1
  }
  await writeFile(join(logs, 'results.json'), JSON.stringify(results, null, 2))
  await cp(logs, output, { recursive: true })
  await preserveFixtures(stage, join(output, 'fixtures'))
} catch (error) {
  failure = error
  throw error
} finally {
  try {
    await cleanupStage(stage)
    await writeFile(join(output, 'staging-cleanup.json'), JSON.stringify({ root: stage.root, removed: true }, null, 2))
  } catch (cleanupError) {
    console.error('Engine staging cleanup failed', cleanupError)
    if (!failure && status === 0) throw cleanupError
  }
}
console.log(`Engine integration ${status === 0 ? 'passed' : 'failed'}. Evidence: ${output}`)
process.exit(status)
