import assert from 'node:assert/strict'
import { test } from 'node:test'
import { releaseDependencies } from '../../scripts/release-cache.mjs'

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
  const first = releaseDependencies(lock)
  assert.deepEqual(first.local, ['desktop', 'preview'])
  assert.deepEqual(releaseDependencies(lock.replace('0.3.1', '0.3.2-beta.1')), first)
  for (const change of [lock.replace('1.0.0', '1.1.0'), lock.replace('abc', 'new'), lock.replace('["runtime"]', '[]')])
    assert.notEqual(releaseDependencies(change).digest, first.digest)
})

test('missing or unsafe package names never generate workflow arguments', () => {
  assert.throws(() => releaseDependencies(lock.replace('desktop', 'desktop\nother')), /.+/)
  assert.throws(() => releaseDependencies(lock.replace('desktop', 'desktop --target-dir')), /Invalid local packages/)
  assert.throws(
    () => releaseDependencies('[[package]]\nname = "third-party"\nsource = "registry+local"'),
    /Invalid local packages/
  )
})
