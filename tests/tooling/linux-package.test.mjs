import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { test } from 'node:test'
import { debianVersion } from '../../scripts/linux-package.mjs'

test(
  'a Debian preview can upgrade to the same stable app version',
  { skip: process.platform !== 'linux' || spawnSync('dpkg', ['--version']).error?.code === 'ENOENT' },
  () => {
    const versions = ['0.3.0', '0.3.1-beta.1', '0.3.1-beta.12', '0.3.1', '0.3.2'].map(debianVersion)
    for (const [i, previous] of versions.slice(0, -1).entries()) {
      const next = versions[i + 1]
      assert.equal(spawnSync('dpkg', ['--compare-versions', previous, 'lt', next]).status, 0, previous + ' → ' + next)
    }
  }
)
