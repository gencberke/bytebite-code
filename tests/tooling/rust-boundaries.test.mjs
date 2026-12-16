import assert from 'node:assert/strict'
import { test } from 'node:test'
import { checkRustBoundaries } from '../../scripts/rust-boundaries.mjs'

function workspace(extra = []) {
  const names = [
    'bytebite-code-engine',
    'bytebite-code-codex',
    'bytebite-code-claude',
    'bytebite-code-queue',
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
  assert.deepEqual(checkRustBoundaries(metadata), [
    'bytebite-code-engine -> tauri-plugin-dialog',
    'bytebite-code-queue -> bytebite-code-desktop'
  ])
  assert.throws(
    () => checkRustBoundaries({ packages: [], workspace_members: [] }),
    /Required workspace package missing/
  )
  metadata.packages[0].dependencies[0].kind = 'unknown'
  assert.throws(() => checkRustBoundaries(metadata), /Invalid dependency metadata/)
})

test('rejects build dependencies across boundaries while allowing dev dependencies', () => {
  const metadata = workspace()
  dependency(metadata, 'bytebite-code-codex', 'bytebite-code-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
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
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> bytebite-code-engine'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> bridge -> bytebite-code-codex'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-engine -> bytebite-code-agent-endpoint'), violations.join('\n'))
  assert.ok(violations.includes('bytebite-code-agent-endpoint -> tauri'), violations.join('\n'))
})
