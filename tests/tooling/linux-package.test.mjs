import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { test } from 'node:test'
import { assetName, releaseFiles } from '../../scripts/update-package.mjs'
import { archVersion, checkArchMetadata } from '../../scripts/arch-package.mjs'
import { debianVersion, linuxOptions } from '../../scripts/linux-package.mjs'

const versions = ['0.3.0', '0.3.1-beta.1', '0.3.1-beta.12', '0.3.1', '0.3.2']

test(
  'a Debian preview can upgrade to the same stable app version',
  { skip: process.platform !== 'linux' || spawnSync('dpkg', ['--version']).error?.code === 'ENOENT' },
  () => {
    const deb = versions.map(debianVersion)
    for (const [i, previous] of deb.slice(0, -1).entries()) {
      const next = deb[i + 1]
      assert.equal(spawnSync('dpkg', ['--compare-versions', previous, 'lt', next]).status, 0, previous + ' → ' + next)
    }
  }
)

test('Linux packaging defaults to Debian and never silently builds the wrong format', () => {
  assert.equal(assetName('x86_64-unknown-linux-gnu'), 'ByteBite-Code-linux-x64.deb')
  assert.equal(linuxOptions(['--channel', 'stable']).arch, false)
  assert.throws(() => linuxOptions(['--format', 'arch', '--channel', 'beta']), /Debian/)
  assert.equal(linuxOptions([]).arch, false)
  assert.throws(() => linuxOptions(['--format', 'other']), /format/)
  assert.throws(() => linuxOptions(['--from-deb', 'package.json']), /require/)
  assert.throws(() => linuxOptions(['--format', 'arch', '--from-deb']))
  assert.deepEqual(linuxOptions(['--format', 'arch', '--from-deb', 'package.json', '--prepare-only']), {
    arch: true,
    record: 'package.json',
    prepareOnly: true
  })
})

test('Arch and Debian can share the Linux target without overwriting files or confusing pacman', () => {
  const triple = 'x86_64-unknown-linux-gnu'
  const deb = releaseFiles(triple)
  const arch = releaseFiles(triple, 'arch')
  assert.equal(new Set([...deb, ...arch]).size, 6)
  assert.equal(deb[1], deb[0] + '.sig')
  assert.equal(arch[0], 'ByteBite-Code-linux-x64.pkg.tar.zst')
  assert.equal(arch[1], arch[0] + '.updater.sig')
  assert.throws(() => releaseFiles('x86_64-pc-windows-msvc', 'arch'))
})

test('Arch metadata must name exactly one expected x86_64 package and release', () => {
  const metadata = 'pkgname = bytebite-code\npkgver = 0.3.1beta12-1\narch = x86_64\n'
  checkArchMetadata(metadata, '0.3.1-beta.12')
  assert.throws(() => checkArchMetadata(metadata, '0.3.1'), /pkgver/)
  assert.throws(() => checkArchMetadata(metadata + 'arch = any', '0.3.1-beta.12'), /arch/)
  assert.throws(() => checkArchMetadata(metadata.replace('bytebite-code', 'other'), '0.3.1-beta.12'), /pkgname/)
  assert.throws(() => archVersion('0.3.1-beta.12\nmalformed'))
})

test(
  'pacman can upgrade through numbered previews to the same stable app version',
  { skip: process.platform !== 'linux' || spawnSync('vercmp', ['1', '2']).error?.code === 'ENOENT' },
  () => {
    const arch = versions.map((version) => `${archVersion(version)}-1`)
    for (const [i, previous] of arch.slice(0, -1).entries()) {
      const next = arch[i + 1]
      const result = spawnSync('vercmp', [previous, next], { encoding: 'utf8' })
      assert.equal(result.status, 0)
      assert.equal(result.stdout.trim(), '-1', previous + ' → ' + next)
    }
  }
)
