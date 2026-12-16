import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join, resolve } from 'node:path'
import { test } from 'node:test'
import { parseNativeArguments } from '../../scripts/native-arguments.mjs'
import { cleanupStage, preserveFixtures, stageAcceptanceRelease } from '../../scripts/process-staging.mjs'
import { executableName } from '../../scripts/toolchain.mjs'

test(
  'a Windows fixture preserves regular files and records junctions without copying their targets',
  { skip: process.platform !== 'win32' },
  async () => {
    const root = mkdtempSync(join(tmpdir(), 'fixture-links-'))
    try {
      const temporary = join(root, 'stage')
      const destination = join(root, 'evidence')
      const outside = join(root, 'outside')
      mkdirSync(temporary)
      mkdirSync(outside)
      writeFileSync(join(outside, 'external'), 'outside')
      writeFileSync(join(temporary, 'regular'), 'fixture')
      symlinkSync(outside, join(temporary, 'junction'), 'junction')
      await preserveFixtures({ temporary }, destination)
      assert.equal(readFileSync(join(destination, 'regular'), 'utf8'), 'fixture')
      assert.equal(existsSync(join(destination, 'junction')), false)
      assert.deepEqual(JSON.parse(readFileSync(join(destination, 'omitted-links.json'), 'utf8')), ['junction'])
    } finally {
      rmSync(root, { recursive: true, force: true })
    }
  }
)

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
  parseNativeArguments([
    '--runner',
    '/private/tmp/run',
    '--binary',
    '/private/tmp/bin/bytebite-code-desktop',
    '--codex'
  ])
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

test('--stage selects an explicit release build only for the launching runner', () => {
  assert.deepEqual(parseNativeArguments(['--built', '--stage', 'kept build', '--release']).options, {
    '--stage': 'kept build'
  })
  assert.throws(() => parseNativeArguments(['--built', '--stage', 'kept build']), /--stage needs --built and --release/)
  assert.throws(
    () => parseNativeArguments(['--release', '--stage', 'kept build']),
    /--stage needs --built and --release/
  )
  assert.throws(() => parseNativeArguments(['--built', '--release', '--stage']), /--stage needs a value/)
  assert.throws(
    () => parseNativeArguments(['--built', '--release', '--stage', '/kept', '--stage', '/another']),
    /--stage was given more than once/
  )
  assert.throws(
    () => parseNativeArguments(['--built', '--release', '--stage', '/kept', '--runner', '/run']),
    /--stage is only for the launching runner/
  )
})

test('the runner refuses a merged argument before it starts any work', () => {
  // Outside a repository, with git pointed nowhere: if the refusal were missing,
  // the runner would stop at identifying the source tree, never at a build.
  const directory = mkdtempSync(join(tmpdir(), 'bytebite-code-arguments-'))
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

const expectedExecutables = [
  'bytebite-code-desktop',
  'bytebite-code-fake-provider',
  'bytebite-code-launcher',
  'bytebite-code-scripted-codex',
  'bytebite-code-scripted-claude',
  'bytebite-code-scripted-antigravity',
  'bytebite-code-scripted-opencode',
  ...(process.platform === 'win32' ? ['bytebite-code-wire-recorder'] : [])
].map(executableName)
const sha256 = (value) => createHash('sha256').update(value).digest('hex')

function retainedStage(t) {
  const root = mkdtempSync(join(tmpdir(), 'bytebite-code-retained-arguments-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  const bin = join(root, 'bin')
  mkdirSync(bin)
  const binaries = expectedExecutables.map((name) => {
    const payload = `fixture for ${name}\n`
    writeFileSync(join(bin, name), payload, { mode: 0o755 })
    return { staged: `/original/build/bin/${name}`, sha256: sha256(payload) }
  })
  const identityPath = join(root, 'identity.json')
  const identity = {
    profile: 'release',
    targetDirectory: 'target',
    features: { 'bytebite-code-desktop': ['acceptance'] },
    frontend: { VITE_BYTEBITE_CODE_ACCEPTANCE: '1', tauriConfig: 'apps/desktop/src-tauri/tauri.acceptance.conf.json' },
    stage: { binaries }
  }
  const record = () => writeFileSync(identityPath, JSON.stringify(identity))
  record()
  const stage = async () => {
    const staged = await stageAcceptanceRelease(root)
    t.after(() => cleanupStage(staged))
    return staged
  }
  return { root, bin, identityPath, identity, record, stage }
}

test('acceptance copies every recorded executable out of the explicitly selected stage', async (t) => {
  const fixture = retainedStage(t)
  const stage = await fixture.stage()
  assert.notEqual(stage.root, fixture.root)
  assert.deepEqual(stage.selectedBuild, { identityPath: fixture.identityPath, identity: fixture.identity })
  assert.deepEqual(
    stage.binaries.map(({ staged }) => basename(staged)),
    expectedExecutables
  )
  for (const [index, binary] of stage.binaries.entries()) {
    assert.equal(binary.source, join(fixture.bin, expectedExecutables[index]))
    assert.equal(binary.sha256, fixture.identity.stage.binaries[index].sha256)
    assert.equal(sha256(readFileSync(binary.staged)), binary.sha256)
  }
})

test('acceptance refuses debug and measurement stage identities', async (t) => {
  const fixture = retainedStage(t)
  fixture.identity.profile = 'debug'
  fixture.record()
  await assert.rejects(fixture.stage(), /must have the release profile/)
  fixture.identity.profile = 'release'
  fixture.identity.features['bytebite-code-desktop'].push('measure')
  fixture.identity.targetDirectory = 'target/measure'
  fixture.record()
  await assert.rejects(fixture.stage(), /must be a normal acceptance build/)
})

test('acceptance refuses a changed executable or an incomplete name set', async (t) => {
  const fixture = retainedStage(t)
  writeFileSync(join(fixture.bin, executableName('bytebite-code-scripted-antigravity')), 'changed after the build')
  await assert.rejects(fixture.stage(), /bytebite-code-scripted-antigravity(\.exe)? differs from its identity record/)
  const records = fixture.identity.stage.binaries
  const last = records.pop()
  fixture.record()
  await assert.rejects(fixture.stage(), /must list every acceptance executable/)
  records.push({ ...last, staged: records[0].staged })
  fixture.record()
  await assert.rejects(fixture.stage(), /duplicate executable 'bytebite-code-desktop(\.exe)?'/)
})
