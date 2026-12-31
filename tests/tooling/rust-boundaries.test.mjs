import assert from 'node:assert/strict'
import { test } from 'node:test'
import { checkRustBoundaries } from '../../scripts/rust-boundaries.mjs'

const presentation = 'bytebite-code-native'
const client = 'bytebite-code-native-client'

function workspace(extra = []) {
  const names = [
    'bytebite-code-engine',
    'bytebite-code-codex',
    'bytebite-code-claude',
    'bytebite-code-queue',
    presentation,
    client,
    'bridge',
    ...extra
  ]
  const packages = names.map((name) => ({
    id: name,
    name,
    manifest_path: `/workspace/${name}/Cargo.toml`,
    dependencies: []
  }))
  return { packages, workspace_members: names }
}

function dependency(metadata, from, to, options = {}) {
  metadata.packages
    .find((pkg) => pkg.name === from)
    .dependencies.push({
      name: to,
      kind: null,
      path: `/workspace/${to}`,
      ...options
    })
}

test('permits adapter dev dependencies but rejects non-dev paths through workspace crates', () => {
  const metadata = workspace()
  dependency(metadata, 'bytebite-code-codex', 'bytebite-code-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'bytebite-code-queue', 'bridge', { optional: true, target: 'cfg(windows)', rename: 'alias' })
  dependency(metadata, 'bridge', 'bytebite-code-claude')
  dependency(metadata, 'bytebite-code-codex', 'bridge')
  dependency(metadata, 'bridge', 'bytebite-code-engine')
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('bytebite-code-queue -> bridge -> bytebite-code-claude'))
  assert.ok(violations.includes('bytebite-code-codex -> bridge -> bytebite-code-engine'))
})

test('rejects Tauri and desktop dependencies and malformed metadata', () => {
  const metadata = workspace(['bytebite-code-desktop'])
  dependency(metadata, 'bytebite-code-engine', 'tauri-plugin-dialog', { path: null, optional: true })
  dependency(metadata, 'bytebite-code-queue', 'bytebite-code-desktop')
  dependency(metadata, 'bytebite-code-engine', client)
  dependency(metadata, 'bytebite-code-queue', 'gpui_platform', { path: null, target: 'cfg(windows)' })
  assert.deepEqual(checkRustBoundaries(metadata), [
    'bytebite-code-engine -> tauri-plugin-dialog',
    'bytebite-code-engine -> bytebite-code-native-client',
    'bytebite-code-queue -> bytebite-code-desktop',
    'bytebite-code-queue -> gpui_platform'
  ])
  assert.throws(
    () => checkRustBoundaries({ packages: [], workspace_members: [] }),
    /Required workspace package missing/
  )
  metadata.packages[0].dependencies[0].kind = 'unknown'
  assert.throws(() => checkRustBoundaries(metadata), /Invalid dependency metadata/)
})

test('rejects build dependencies across boundaries', () => {
  const metadata = workspace()
  dependency(metadata, 'bytebite-code-codex', 'bytebite-code-queue', { kind: 'build' })
  dependency(metadata, 'bytebite-code-engine', 'bytebite-code-claude', { kind: 'build' })
  assert.deepEqual(checkRustBoundaries(metadata), [
    'bytebite-code-engine -> bytebite-code-claude',
    'bytebite-code-codex -> bytebite-code-queue'
  ])
})

test('keeps the process constructor free of our crates and Git reads apart from providers', () => {
  const metadata = workspace([
    'bytebite-code-owned-process',
    'bytebite-code-checkpoint',
    'bytebite-code-runtime',
    'bytebite-code-contracts'
  ])
  dependency(metadata, 'bytebite-code-checkpoint', 'bytebite-code-owned-process', { target: 'cfg(windows)' })
  dependency(metadata, 'bytebite-code-runtime', 'bytebite-code-owned-process', { target: 'cfg(windows)' })
  dependency(metadata, 'bytebite-code-owned-process', 'windows-sys', { path: null })
  dependency(metadata, 'bytebite-code-checkpoint', 'bytebite-code-runtime', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'bytebite-code-owned-process', 'bytebite-code-contracts')
  dependency(metadata, 'bytebite-code-runtime', 'bridge')
  dependency(metadata, 'bridge', 'bytebite-code-checkpoint')
  dependency(metadata, 'bytebite-code-checkpoint', 'bytebite-code-runtime')
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('bytebite-code-owned-process -> bytebite-code-contracts'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-runtime -> bridge -> bytebite-code-checkpoint'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-checkpoint -> bytebite-code-runtime'), violations.join('\n'))
})

test('keeps the agent endpoint and the engine apart in both directions', () => {
  const metadata = workspace(['bytebite-code-agent-endpoint', 'bytebite-code-contracts'])
  dependency(metadata, 'bytebite-code-agent-endpoint', 'bytebite-code-contracts')
  dependency(metadata, 'bytebite-code-engine', 'bytebite-code-contracts')
  dependency(metadata, 'bytebite-code-agent-endpoint', 'bytebite-code-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'bytebite-code-agent-endpoint', 'bridge')
  dependency(metadata, 'bridge', 'bytebite-code-codex')
  dependency(metadata, 'bytebite-code-engine', 'bytebite-code-agent-endpoint')
  dependency(metadata, 'bytebite-code-agent-endpoint', 'tauri', { path: null })
  dependency(metadata, 'bytebite-code-agent-endpoint', 'bytebite-code-engine')
  dependency(metadata, 'bytebite-code-agent-endpoint', presentation)
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> bytebite-code-native'))
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> bytebite-code-engine'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> bridge -> bytebite-code-codex'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-engine -> bytebite-code-agent-endpoint'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> tauri'), violations.join('\n'))
})

test('the shared endpoint suite is only ever a development dependency', () => {
  const suite = 'bytebite-code-agent-endpoint-conformance'
  const metadata = workspace([suite])
  dependency(metadata, suite, 'bytebite-code-engine')
  dependency(metadata, 'bytebite-code-codex', suite, { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'bridge', suite)
  assert.deepEqual(checkRustBoundaries(metadata), [`bridge -> ${suite}`])
})

test('presentation can reach native services only through the client, even under aliases', () => {
  const metadata = workspace([
    'bytebite-code-remote',
    'bytebite-code-contracts',
    'bytebite-code-opencode',
    'bytebite-code-runtime'
  ])
  dependency(metadata, presentation, client, { rename: 'app' })
  dependency(metadata, presentation, 'gpui', { path: null })
  dependency(metadata, presentation, 'bytebite-code-contracts')
  dependency(metadata, presentation, 'rusqlite', { path: null, rename: 'storage', kind: 'dev' })
  const services = ['bytebite-code-engine', 'bytebite-code-remote', 'bytebite-code-opencode', 'bytebite-code-runtime']
  for (const name of services) dependency(metadata, client, name)
  dependency(metadata, client, 'rusqlite', { path: null })
  assert.deepEqual(checkRustBoundaries(metadata), [])

  for (const name of services) dependency(metadata, presentation, name, { rename: 'alias-' + name })
  dependency(metadata, presentation, 'rusqlite', { path: null, rename: 'storage', kind: 'build' })
  dependency(metadata, presentation, 'libsqlite3-sys', { path: null, rename: 'ffi' })
  dependency(metadata, presentation, 'tauri', { path: null })
  assert.deepEqual(
    checkRustBoundaries(metadata),
    [...services, 'rusqlite', 'libsqlite3-sys', 'tauri'].map((name) => presentation + ' -> ' + name)
  )
})

test('a shared local dependency cannot bypass the native client', () => {
  const metadata = workspace(['bytebite-code-runtime'])
  dependency(metadata, presentation, client, { rename: 'app' })
  dependency(metadata, client, 'bytebite-code-runtime')
  dependency(metadata, 'bytebite-code-runtime', 'rusqlite', { path: null, rename: 'db' })
  dependency(metadata, 'bridge', 'bytebite-code-runtime')
  dependency(metadata, 'bridge', 'bytebite-code-codex')
  assert.deepEqual(checkRustBoundaries(metadata), [])

  dependency(metadata, presentation, 'bridge', { optional: true, target: 'cfg(windows)', rename: client })
  assert.deepEqual(checkRustBoundaries(metadata).sort(), [
    'bytebite-code-native -> bridge -> bytebite-code-codex',
    'bytebite-code-native -> bridge -> bytebite-code-runtime',
    'bytebite-code-native -> bridge -> bytebite-code-runtime -> rusqlite'
  ])
})

test('native client stays windowless across normal, build and target-specific dependency paths', () => {
  const metadata = workspace()
  dependency(metadata, client, 'bridge')
  dependency(metadata, client, 'gpui', { path: null, rename: 'window', kind: 'dev' })
  dependency(metadata, 'bridge', 'tauri', { path: null, kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])

  dependency(metadata, client, 'gpui', { path: null, rename: 'window' })
  dependency(metadata, client, 'tauri', { path: null, rename: 'shell' })
  dependency(metadata, 'bridge', presentation, { rename: 'screens' })
  dependency(metadata, 'bridge', 'gpui_platform', { path: null, target: 'cfg(unix)' })
  dependency(metadata, 'bridge', 'gpui-component', { path: null, optional: true })
  dependency(metadata, 'bridge', 'tauri-build', { path: null, kind: 'build', rename: 'bundle' })
  assert.deepEqual(checkRustBoundaries(metadata), [
    'bytebite-code-native-client -> gpui',
    'bytebite-code-native-client -> tauri',
    'bytebite-code-native-client -> bridge -> bytebite-code-native',
    'bytebite-code-native-client -> bridge -> gpui_platform',
    'bytebite-code-native-client -> bridge -> gpui-component',
    'bytebite-code-native-client -> bridge -> tauri-build'
  ])
})

test('desktop operations are shared by the hosts without pulling in a host or the engine', () => {
  const platform = 'bytebite-code-desktop-platform'
  const metadata = workspace([platform, 'bytebite-code-desktop'])
  dependency(metadata, presentation, platform)
  dependency(metadata, 'bytebite-code-desktop', platform)
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'bytebite-code-engine', platform)
  dependency(metadata, platform, 'bridge')
  dependency(metadata, 'bridge', 'gpui', { path: null })
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('bytebite-code-engine -> bytebite-code-desktop-platform'))
  assert.ok(violations.includes('bytebite-code-desktop-platform -> bridge -> gpui'))
})
