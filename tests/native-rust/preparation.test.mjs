// These checks never start an executable from the supplied build directory.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import test from 'node:test'
import { fileSha256, nativeExecutables } from '../../scripts/process-staging.mjs'
import { checkWelcome } from './screens.mjs'
import { privateEnvironment } from './scratch.mjs'

function run(script, ...args) {
  return spawnSync(process.execPath, ['tests/native-rust/' + script, ...args], { encoding: 'utf8', windowsHide: true })
}

test('both hosts discard inherited WebView2 and provider overrides', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'bbc-home-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  const home = join(root, 'home')
  const keys = ['WEBVIEW2_USER_DATA_FOLDER', 'WEBVIEW2_BROWSER_EXECUTABLE_FOLDER', 'CODEX_HOME', 'GIT_WORK_TREE']
  for (const key of keys) {
    const original = process.env[key]
    process.env[key] = 'unrelated'
    t.after(() => {
      if (original === undefined) delete process.env[key]
      else process.env[key] = original
    })
  }
  const env = await privateEnvironment(home, root)
  for (const key of keys) assert.ok(!Object.hasOwn(env, key))
  assert.equal(env.HOME, home)
  assert.equal(env.TMPDIR, root)
  if (process.platform === 'win32') {
    assert.equal(env.USERPROFILE, home)
    assert.equal(env.LOCALAPPDATA, join(home, 'Local'))
  }
})

test('a relocated beta stage must still match the pinned source and every local binary', async (t) => {
  const root = await mkdtemp(join(tmpdir(), 'bbc-stage-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  await mkdir(join(root, 'bin'))
  const binaries = []
  for (const path of nativeExecutables('release')) {
    const file = basename(path)
    const local = join(root, 'bin', file)
    await writeFile(local, file)
    binaries.push({ staged: join('old-location', 'bin', file), sha256: await fileSha256(local) })
  }
  const identity = {
    source: { commit: '8e353f04af16718bc9c9d6a9f10e8f950ee8b891', uncommittedFiles: 0 },
    sourceChangedDuringBuild: false,
    profile: 'release',
    targetDirectory: 'target',
    platform: process.platform,
    arch: process.arch,
    features: { 'bytebite-code-desktop': ['acceptance'] },
    frontend: { VITE_BYTEBITE_CODE_ACCEPTANCE: '1', tauriConfig: 'apps/desktop/src-tauri/tauri.acceptance.conf.json' },
    stage: { binaries }
  }
  const check = async () => {
    await writeFile(join(root, 'identity.json'), JSON.stringify(identity))
    return run('reference.mjs', root, '--check-stage')
  }
  const accepted = await check()
  assert.equal(accepted.status, 0, accepted.stderr)
  assert.equal(JSON.parse(accepted.stdout).verified, binaries.length)
  identity.source.uncommittedFiles = 1
  assert.notEqual((await check()).status, 0)
  identity.source.uncommittedFiles = 0
  await writeFile(join(root, 'bin', basename(binaries[0].staged)), 'changed')
  assert.match((await check()).stderr, /changed executable/)
})

test('export follows the target window policy and keeps the common script identical', () => {
  const steps = (name, target) => {
    const result = run('journey-input.mjs', name, target)
    assert.equal(result.status, 0, result.stderr)
    return JSON.parse(result.stdout)
  }
  const hasIntake = (target) => steps('window-commands', target).some((step) => step.op === 'hold_intake')
  assert.equal(hasIntake('darwin'), false)
  assert.equal(hasIntake('linux'), true)
  assert.deepEqual(steps('session-keys', 'linux'), steps('session-keys', 'win32'))
  assert.deepEqual(steps('screens', 'darwin'), steps('screens', 'linux'))
})

test('the welcome capture requires a scripted handshake without work', () => {
  const outgoing = (method) => ({ direction: 'out', message: { method } })
  const ready = outgoing('initialized')
  checkWelcome([ready, outgoing('account/read')])
  assert.throws(() => checkWelcome([]), /missing scripted peer/)
  assert.throws(() => checkWelcome([ready, outgoing('turn/start')]), /unexpected work/)
})
