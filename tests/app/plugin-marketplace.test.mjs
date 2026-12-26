import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectTransport, disconnectTransport, gate, importRealSource } from './scripted-engine-connection.ts'

const { createRealSessionSource } = await importRealSource(
  () => import('../../apps/desktop/src/real-source/session-source.ts')
)

test('reopening a catalog waits for native cancellation and skips an abandoned reopen', async (t) => {
  const cleanup = gate()
  const started = gate()
  const reads = []
  let cancelling = false
  connectTransport({
    async invoke(name, args) {
      if (name === 'cancel_plugin_read') {
        assert.equal(args.readId, reads[0])
        cancelling = true
      }
      if (name !== 'plugin_marketplace') return
      reads.push(args.readId)
      if (reads.length === 1) {
        started.release()
        await cleanup.promise
        throw new Error('Catalog read cancelled.')
      }
      return []
    }
  })
  t.after(disconnectTransport)
  const { extensions } = createRealSessionSource()
  assert.ok(extensions)
  const request = { instance: 'claude', binding: 'profile', change: null }
  const first = new AbortController()
  const listing = extensions.marketplace(request, first.signal)
  await started.promise
  first.abort()
  const second = new AbortController()
  const abandoned = extensions.marketplace(request, second.signal)
  const skipped = abandoned.catch((error) => error.name)
  second.abort()
  const reopened = extensions.marketplace(request, new AbortController().signal)
  await setImmediate()
  assert.ok(cancelling)
  assert.equal(reads.length, 1)
  cleanup.release()
  await assert.rejects(listing, /cancelled/)
  assert.equal(await skipped, 'AbortError')
  assert.deepEqual(await reopened, [])
  assert.equal(reads.length, 2)
  assert.notEqual(reads[0], reads[1])
})
