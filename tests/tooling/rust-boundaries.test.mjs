import assert from 'node:assert/strict'
import { test } from 'node:test'
import { checkRustBoundaries } from '../../scripts/rust-boundaries.mjs'

function workspace(extra = []) {
  const names = ['sphyrna-engine', 'sphyrna-codex', 'sphyrna-claude', 'sphyrna-queue', 'bridge', ...extra]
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
  dependency(metadata, 'sphyrna-codex', 'sphyrna-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'sphyrna-queue', 'bridge', { optional: true, target: 'cfg(windows)', rename: 'alias' })
  dependency(metadata, 'bridge', 'sphyrna-claude')
  dependency(metadata, 'sphyrna-codex', 'bridge')
  dependency(metadata, 'bridge', 'sphyrna-engine')
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('sphyrna-queue -> bridge -> sphyrna-claude'))
  assert.ok(violations.includes('sphyrna-codex -> bridge -> sphyrna-engine'))
})

test('rejects Tauri and desktop dependencies and malformed metadata', () => {
  const metadata = workspace(['sphyrna-desktop'])
  dependency(metadata, 'sphyrna-engine', 'tauri-plugin-dialog', { path: null, optional: true })
  dependency(metadata, 'sphyrna-queue', 'sphyrna-desktop')
  assert.deepEqual(checkRustBoundaries(metadata), [
    'sphyrna-engine -> tauri-plugin-dialog',
    'sphyrna-queue -> sphyrna-desktop'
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
  dependency(metadata, 'sphyrna-codex', 'sphyrna-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'sphyrna-codex', 'sphyrna-queue', { kind: 'build' })
  dependency(metadata, 'sphyrna-engine', 'sphyrna-claude', { kind: 'build' })
  assert.deepEqual(checkRustBoundaries(metadata), [
    'sphyrna-engine -> sphyrna-claude',
    'sphyrna-codex -> sphyrna-queue'
  ])
})

test('keeps the process constructor free of our crates and Git reads apart from providers', () => {
  const metadata = workspace(['sphyrna-owned-process', 'sphyrna-checkpoint', 'sphyrna-runtime', 'sphyrna-contracts'])
  dependency(metadata, 'sphyrna-checkpoint', 'sphyrna-owned-process', { target: 'cfg(windows)' })
  dependency(metadata, 'sphyrna-runtime', 'sphyrna-owned-process', { target: 'cfg(windows)' })
  dependency(metadata, 'sphyrna-owned-process', 'windows-sys', { path: null })
  dependency(metadata, 'sphyrna-checkpoint', 'sphyrna-runtime', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'sphyrna-owned-process', 'sphyrna-contracts')
  dependency(metadata, 'sphyrna-runtime', 'bridge')
  dependency(metadata, 'bridge', 'sphyrna-checkpoint')
  dependency(metadata, 'sphyrna-checkpoint', 'sphyrna-runtime')
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('sphyrna-owned-process -> sphyrna-contracts'), violations.join('\n'))
  assert.ok(violations.includes('sphyrna-runtime -> bridge -> sphyrna-checkpoint'), violations.join('\n'))
  assert.ok(violations.includes('sphyrna-checkpoint -> sphyrna-runtime'), violations.join('\n'))
})

test('keeps the agent endpoint and the engine apart in both directions', () => {
  const metadata = workspace(['sphyrna-agent-endpoint', 'sphyrna-contracts'])
  dependency(metadata, 'sphyrna-agent-endpoint', 'sphyrna-contracts')
  dependency(metadata, 'sphyrna-engine', 'sphyrna-contracts')
  dependency(metadata, 'sphyrna-agent-endpoint', 'sphyrna-engine', { kind: 'dev' })
  assert.deepEqual(checkRustBoundaries(metadata), [])
  dependency(metadata, 'sphyrna-agent-endpoint', 'bridge')
  dependency(metadata, 'bridge', 'sphyrna-codex')
  dependency(metadata, 'sphyrna-engine', 'sphyrna-agent-endpoint')
  dependency(metadata, 'sphyrna-agent-endpoint', 'tauri', { path: null })
  dependency(metadata, 'sphyrna-agent-endpoint', 'sphyrna-engine')
  const violations = checkRustBoundaries(metadata)
  assert.ok(violations.includes('sphyrna-agent-endpoint -> sphyrna-engine'), violations.join('\n'))
  assert.ok(violations.includes('sphyrna-agent-endpoint -> bridge -> sphyrna-codex'), violations.join('\n'))
  assert.ok(violations.includes('sphyrna-engine -> sphyrna-agent-endpoint'), violations.join('\n'))
  assert.ok(violations.includes('sphyrna-agent-endpoint -> tauri'), violations.join('\n'))
})
