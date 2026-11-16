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
