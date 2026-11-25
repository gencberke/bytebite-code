import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { parseNativeArguments } from '../../scripts/native-arguments.mjs'

test('documented native invocations are accepted', () => {
  const parsed = parseNativeArguments(['--built', '--projects', '--case', 'PJMigration-success'])
  assert.deepEqual([...parsed.switches], ['--built', '--projects'])
  assert.deepEqual(parsed.options, { '--case': 'PJMigration-success' })
  assert.equal(parseNativeArguments([]).switches.size, 0)
  parseNativeArguments(['--history', '--live', '--case', 'H6'])
  parseNativeArguments(['--built', '--release', '--ui-parity', '--case', 'chat-scroll'])
  parseNativeArguments(['--built', '--installed-questions', '--live', '--case', 'codex'])
  parseNativeArguments(['--built', '--holistic', '--case', 'daily-driver'])
  // The runner's own child process.
  parseNativeArguments(['--runner', '/private/tmp/run', '--binary', '/private/tmp/bin/sphyrna-desktop', '--codex'])
})

test('an unknown flag is refused by name', () => {
  assert.throws(() => parseNativeArguments(['--built', '--project']), /Unknown argument '--project'/)
  assert.throws(() => parseNativeArguments(['PJ1']), /Unknown argument 'PJ1'/)
  // The retired mock suite (D-56) is refused like any other unknown flag.
  assert.throws(() => parseNativeArguments(['--mock']), /Unknown argument '--mock'/)
})

test('several flags merged into one shell word are refused, not run as the full suite', () => {
  assert.throws(
    () => parseNativeArguments(['--built', '--projects --case PJMigration-success']),
    /Unknown argument '--projects --case PJMigration-success'/
  )
})

test('--case needs a value of its own', () => {
  assert.throws(() => parseNativeArguments(['--projects', '--case']), /--case needs a value$/)
  assert.throws(() => parseNativeArguments(['--case', '--projects']), /--case needs a value, not '--projects'/)
  assert.throws(() => parseNativeArguments(['--case', '']), /--case needs a value/)
  assert.throws(() => parseNativeArguments(['--case', 'PJ1', '--case', 'PJ2']), /--case was given more than once/)
})

test('the runner refuses a merged argument before it starts any work', () => {
  // Outside a repository, with git pointed nowhere: if the refusal were missing,
  // the runner would stop at identifying the source tree, never at a build.
  const directory = mkdtempSync(join(tmpdir(), 'sphyrna-arguments-'))
  try {
    const result = spawnSync(
      process.execPath,
      [resolve('scripts/native-acceptance.mjs'), '--projects --case PJMigration-success'],
      {
        cwd: directory,
        encoding: 'utf8',
        env: { ...process.env, GIT_DIR: join(directory, 'missing') },
        timeout: 30_000
      }
    )
    assert.equal(result.status, 2)
    assert.match(result.stderr, /Unknown argument '--projects --case PJMigration-success'/)
    assert.match(result.stderr, /Usage: pnpm test:native/)
  } finally {
    rmSync(directory, { recursive: true, force: true })
  }
})
