import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import {
  channelForVersion,
  nextReleaseVersion,
  parseReleaseTags,
  parseReleaseVersion,
  replaceCargoWorkspaceVersion,
  replaceJsonVersion
} from '../../scripts/release-version.mjs'
import { updateBuild } from '../../scripts/update-package.mjs'

test('a failed lock refresh leaves the same Beta available on retry', (t) => {
  const cwd = mkdtempSync(join(tmpdir(), 'bytebite-release-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  const script = fileURLToPath(new URL('../../scripts/release-version.mjs', import.meta.url))
  const release = () => spawnSync(process.execPath, [script, 'beta', '--offline'], { cwd, encoding: 'utf8' })
  mkdirSync(join(cwd, 'apps/desktop/src-tauri'), { recursive: true })
  mkdirSync(join(cwd, 'apps/remote/transport'), { recursive: true })
  const files = {
    'Cargo.toml': '[workspace]\nmembers = ["app"]\n[workspace.package]\nversion = "0.2.22"\n',
    'Cargo.lock': 'version = 4\n',
    'apps/remote/package.json': '{\n  "version": "0.2.22"\n}\n',
    'apps/remote/transport/Cargo.lock':
      'version = 4\n\n[[package]]\nname = "bytebite-code-remote-wire"\nversion = "0.2.22"\n',
    'apps/desktop/package.json': '{\n  "version": "0.2.22"\n}\n',
    'apps/desktop/src-tauri/tauri.conf.json': '{\n  "version": "0.2.22"\n}\n'
  }
  for (const [file, text] of Object.entries(files)) writeFileSync(join(cwd, file), text)
  assert.equal(release().status, 1, 'missing workspace member')
  for (const [file, text] of Object.entries(files)) assert.equal(readFileSync(join(cwd, file), 'utf8'), text)

  mkdirSync(join(cwd, 'app/src'), { recursive: true })
  writeFileSync(join(cwd, 'app/Cargo.toml'), '[package]\nname = "app"\nversion.workspace = true\n')
  writeFileSync(join(cwd, 'app/src/lib.rs'), '')
  const retry = release()
  assert.equal(retry.status, 0, retry.stderr)
  for (const file of Object.keys(files)) assert.match(readFileSync(join(cwd, file), 'utf8'), /"0\.2\.23-beta\.1"/)
})

test('parseReleaseVersion and channelForVersion accept Stable X.Y.Z and Beta X.Y.Z-beta.N only', () => {
  assert.deepEqual(parseReleaseVersion('0.2.22'), {
    major: 0,
    minor: 2,
    patch: 22,
    beta: null,
    base: '0.2.22',
    channel: 'stable',
    text: '0.2.22'
  })
  assert.deepEqual(parseReleaseVersion('0.2.23-beta.12'), {
    major: 0,
    minor: 2,
    patch: 23,
    beta: 12,
    base: '0.2.23',
    channel: 'beta',
    text: '0.2.23-beta.12'
  })
  assert.equal(channelForVersion('0.2.22'), 'stable')
  assert.equal(channelForVersion('0.2.23-beta.1'), 'beta')

  for (const invalid of ['0.2.23-beta.0', '0.2.23-alpha.1', '0.2.23-beta', '0.2.23+1', 'v0.2.23', '0.2']) {
    assert.throws(() => parseReleaseVersion(invalid), /Invalid release version/)
  }
})

test('Beta versions advance independently without inflating Stable and promote cleanly', () => {
  // Stable 0.2.22 -> first Beta 0.2.23-beta.1
  assert.equal(
    nextReleaseVersion({ current: '0.2.22', channel: 'beta', existingVersions: ['0.2.22'] }),
    '0.2.23-beta.1'
  )

  // Beta 0.2.23-beta.1 -> 0.2.23-beta.2 -> respects remote/existing tags
  assert.equal(
    nextReleaseVersion({
      current: '0.2.23-beta.1',
      channel: 'beta',
      existingVersions: ['0.2.22', '0.2.23-beta.1']
    }),
    '0.2.23-beta.2'
  )
  assert.equal(
    nextReleaseVersion({
      current: '0.2.23-beta.1',
      channel: 'beta',
      existingVersions: ['0.2.23-beta.1', '0.2.23-beta.2', '0.2.23-beta.9']
    }),
    '0.2.23-beta.10'
  )

  // Promote Beta 0.2.23-beta.10 -> Stable 0.2.23
  assert.equal(
    nextReleaseVersion({
      current: '0.2.23-beta.10',
      channel: 'stable',
      existingVersions: ['0.2.22', '0.2.23-beta.10']
    }),
    '0.2.23'
  )

  // Starting a new Beta series on a chosen base version (minor or explicit)
  assert.equal(nextReleaseVersion({ current: '0.2.23', channel: 'beta', target: 'minor' }), '0.3.0-beta.1')
  assert.equal(
    nextReleaseVersion({
      current: '0.2.23-beta.2',
      channel: 'beta',
      target: '0.3.0',
      existingVersions: ['0.3.0-beta.1']
    }),
    '0.3.0-beta.2'
  )

  // Independent Stable hotfix while Beta is ahead
  assert.equal(
    nextReleaseVersion({
      current: '0.3.0-beta.2',
      channel: 'stable',
      target: '0.2.24',
      existingVersions: ['0.2.23', '0.3.0-beta.2']
    }),
    '0.2.24'
  )

  // Auto-skips already-shipped stable bases when starting a new Beta
  assert.equal(
    nextReleaseVersion({
      current: '0.2.22',
      channel: 'beta',
      existingVersions: ['0.2.22', '0.2.23']
    }),
    '0.2.24-beta.1'
  )
})

test('nextReleaseVersion rejects colliding or mischanneled targets', () => {
  assert.throws(
    () => nextReleaseVersion({ current: '0.2.23-beta.2', channel: 'stable', existingVersions: ['0.2.23'] }),
    /already exists/
  )
  assert.throws(
    () => nextReleaseVersion({ current: '0.2.22', channel: 'stable', target: '0.2.23-beta.1' }),
    /without a -beta suffix/
  )
  assert.throws(
    () => nextReleaseVersion({ current: '0.2.22', channel: 'beta', target: '0.2.22', existingVersions: ['0.2.22'] }),
    /Stable 0\.2\.22 already exists/
  )
  assert.throws(
    () =>
      nextReleaseVersion({
        current: '0.2.22',
        channel: 'beta',
        target: '0.2.23-beta.1',
        existingVersions: ['0.2.23-beta.1']
      }),
    /already exists/
  )
})

test('version file updaters touch only the intended version fields and tag parsing ignores junk', () => {
  const cargo =
    '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.2.22"\n\n[workspace.dependencies]\nserde = { version = "1" }\n'
  assert.equal(
    replaceCargoWorkspaceVersion(cargo, '0.2.23-beta.1'),
    '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.2.23-beta.1"\n\n[workspace.dependencies]\nserde = { version = "1" }\n'
  )

  const pkg = '{\n  "name": "@bytebite-code/desktop",\n  "version": "0.2.22",\n  "dependencies": { "x": "1.0.0" }\n}\n'
  assert.equal(
    replaceJsonVersion(pkg, '0.2.23-beta.1'),
    '{\n  "name": "@bytebite-code/desktop",\n  "version": "0.2.23-beta.1",\n  "dependencies": { "x": "1.0.0" }\n}\n'
  )

  assert.deepEqual(parseReleaseTags(['v0.2.22', 'v0.2.23-beta.1', 'notes', 'v0.2.23-alpha.1', '']), [
    '0.2.22',
    '0.2.23-beta.1'
  ])
})

test('updateBuild rejects a channel that disagrees with the version', () => {
  const clean = { commit: 'abc', dirty: false }
  assert.throws(() => updateBuild('stable', {}, clean, '0.2.23-beta.1'), /belongs to beta, not stable/)
  assert.throws(() => updateBuild('beta', {}, clean, '0.2.23'), /belongs to stable, not beta/)
})
