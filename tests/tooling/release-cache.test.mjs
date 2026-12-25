import assert from 'node:assert/strict'
import { test } from 'node:test'
import { releaseDependencies } from '../../scripts/release-cache.mjs'

const manifest = `[workspace.package]
version = "0.3.1"
[profile.release]
opt-level = 2
`
const key = (text, config = manifest) => releaseDependencies(text, config)

const lock = `[[package]]
name = "desktop"
version = "0.3.1"
dependencies = ["preview"]
[[package]]
name = "preview"
version = "2.0.0"
dependencies = ["runtime"]
[[package]]
name = "runtime"
source = "registry+https://example.org"
version = "1.0.0"
checksum = "abc"
`

test('version bumps share dependency work, while local binaries and path patches are always excluded', () => {
  const first = key(lock)
  assert.deepEqual(first.local, ['desktop', 'preview'])
  assert.deepEqual(key(lock.replace('0.3.1', '0.3.2-beta.1'), manifest.replace('0.3.1', '0.3.2-beta.1')), first)
  assert.notEqual(key(lock, manifest.replace('opt-level = 2', 'opt-level = 3')).digest, first.digest)
  for (const change of [lock.replace('1.0.0', '1.1.0'), lock.replace('abc', 'new'), lock.replace('["runtime"]', '[]')])
    assert.notEqual(key(change).digest, first.digest)
})

test('missing or unsafe package names never generate workflow arguments', () => {
  assert.throws(() => key(lock.replace('desktop', 'desktop\nother')), /.+/)
  assert.throws(() => key(lock.replace('desktop', 'desktop --target-dir')), /Invalid local packages/)
  assert.throws(() => key('[[package]]\nname = "third-party"\nsource = "registry+local"'), /Invalid local packages/)
})
