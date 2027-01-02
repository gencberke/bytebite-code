import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { checkPlatformSeams, platformMarkers } from '../../scripts/platform-seams.mjs'

const lists = (overrides = {}) => ({
  seams: [{ seam: 'Store ownership lock', files: ['crates/engine/src/store.rs'] }],
  confinedLater: [],
  testsOfOnePlatform: [],
  ...overrides
})
const sources = (entries) => new Map(Object.entries(entries))

test('a platform is named by an operating-system conditional or a platform library path', () => {
  const named = (source) => platformMarkers(source).map((marker) => marker.line)
  assert.deepEqual(named('#[cfg(unix)]\nfn lock() {}\n#[cfg(not(target_os = "macos"))]\nfn other() {}'), [1, 3])
  assert.deepEqual(
    named('#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]'),
    [1]
  )
  assert.deepEqual(named('if cfg!(target_os = "macos") { return }'), [1])
  assert.deepEqual(named('use std::{\n    os::unix::fs::PermissionsExt,\n    path::Path,\n};'), [2])
  assert.deepEqual(named('let pid = unsafe { libc::getpid() };\nuse windows_sys::Win32::Foundation::HANDLE;'), [1, 2])
  // Features, test builds and prose about a platform are not platform conditionals.
  assert.deepEqual(
    named(
      '#[cfg(test)]\n#[cfg(feature = "measure")]\n#[cfg(any(test, feature = "diagnostics"))]\n' +
        '// #[cfg(unix)] would not help here; macOS has no libc::O_CLOFORK export\n' +
        'let windows = app.webview_windows();\nlet text = "unix and windows";'
    ),
    []
  )
})

test('a platform named outside the lists fails and names the first place', () => {
  const problems = checkPlatformSeams(
    sources({
      'crates/engine/src/store.rs': '#[cfg(windows)]\nfn lock() {}',
      'crates/engine/src/queue.rs': 'fn plain() {}\n#[cfg(unix)]\nfn forked() {}'
    }),
    lists()
  )
  assert.equal(problems.length, 1)
  assert.match(problems[0], /^crates\/engine\/src\/queue\.rs:2 names a platform outside a platform seam/)
})

test('seam files may be platform-neutral; ledger entries must still name a platform', () => {
  const tree = sources({
    'crates/engine/src/store.rs': 'fn lock() {}',
    'crates/engine/src/files.rs': 'fn read() {}',
    'crates/engine/tests/signals.rs': '#![cfg(unix)]\n#[test]\nfn stops() {}',
    'crates/engine/tests/neutral.rs': '#[test]\nfn passes() {}'
  })
  assert.deepEqual(
    checkPlatformSeams(
      tree,
      lists({ testsOfOnePlatform: [{ reason: 'signals', files: ['crates/engine/tests/signals.rs'] }] })
    ),
    []
  )
  const stale = checkPlatformSeams(
    tree,
    lists({
      confinedLater: [{ file: 'crates/engine/src/files.rs', reason: 'reads only on Unix' }],
      testsOfOnePlatform: [
        { reason: 'signals', files: ['crates/engine/tests/signals.rs', 'crates/engine/tests/neutral.rs'] }
      ]
    })
  )
  assert.equal(stale.length, 2)
  assert.match(stale[0], /crates\/engine\/src\/files\.rs no longer names a platform; remove it from "production code/)
  assert.match(stale[1], /crates\/engine\/tests\/neutral\.rs no longer names a platform; remove it from "tests of/)
})

test('a file listed twice or missing from the tree is reported', () => {
  const problems = checkPlatformSeams(
    sources({ 'crates/engine/src/store.rs': '#[cfg(windows)]\nfn lock() {}' }),
    lists({
      confinedLater: [
        { file: 'crates/engine/src/store.rs', reason: 'also a seam' },
        { file: 'crates/engine/src/gone.rs', reason: 'deleted' }
      ]
    })
  )
  assert.deepEqual(problems, [
    'crates/engine/src/store.rs is listed more than once',
    'crates/engine/src/gone.rs is listed but does not exist'
  ])
})

test('the platform inventory includes new Rust files in the GPUI desktop and page helper', (t) => {
  const cwd = mkdtempSync(join(tmpdir(), 'bytebite-platforms-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('GIT_')))
  execFileSync('git', ['init', '-q'], { cwd, env })
  for (const app of ['native', 'native-page']) {
    const directory = join(cwd, 'apps', app, 'src')
    mkdirSync(directory, { recursive: true })
    writeFileSync(join(directory, 'probe.rs'), '#[cfg(unix)]\nfn probe() {}\n')
  }
  const runner = fileURLToPath(new URL('../../scripts/platform-seams.mjs', import.meta.url))
  const inventory = execFileSync(process.execPath, [runner, '--list'], {
    cwd,
    env,
    encoding: 'utf8'
  })
  assert.match(inventory, /apps\/native\/src\/probe\.rs/)
  assert.match(inventory, /apps\/native-page\/src\/probe\.rs/)
})

test('a platform-specific test gate does not admit a production platform dependency in the same view', () => {
  const file = 'apps/native/src/desktop/view.rs'
  const gate = '#[cfg(all(test, feature = "driver", target_os = "macos"))]\nmod tests;'
  const registry = lists({ seams: [], testsOfOnePlatform: [{ files: [file], testGatesOnly: true }] })
  assert.deepEqual(checkPlatformSeams(sources({ [file]: gate }), registry), [])
  const mixed = sources({ [file]: gate + '\n#[cfg(windows)]\nfn render() {}' })
  assert.match(checkPlatformSeams(mixed, registry).join('\n'), /view\.rs:3/)
})
