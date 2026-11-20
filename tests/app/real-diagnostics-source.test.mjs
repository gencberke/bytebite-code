import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { RealDiagnostics } from '../../apps/desktop/src/real-source/diagnostics-source.ts'

test('the log reads lazily, retries a failed read and displays the host warning with its filtered contents', async () => {
  const path = '/private/diagnostics/errors.jsonl'
  let reads = 0
  const source = new RealDiagnostics(async () => {
    reads++
    if (reads === 1) throw 'The local error log is busy. Try again.'
    if (reads === 2) return { path, content: '', warning: null }
    return { path, content: '[provider.check] Codex check failed.', warning: 'Some stored entries could not be read.' }
  })
  const statuses = []
  const stop = source.subscribe(() => statuses.push(source.read().status))
  assert.equal(reads, 0)
  source.retryLog()
  assert.equal(reads, 0)
  source.openLog()
  source.openLog()
  await setImmediate()
  assert.equal(reads, 1)
  assert.equal(source.read().error, 'The local error log is busy. Try again.')
  source.retryLog()
  await setImmediate()
  assert.equal(source.read().status, 'ready')
  assert.equal(source.read().content, '')
  assert.equal(source.read().path, path)
  assert.equal(source.read().warning, undefined)
  source.closeLog()
  assert.equal(source.read().content, '')
  source.openLog()
  await setImmediate()
  assert.equal(source.read().content, '[provider.check] Codex check failed.')
  assert.equal(source.read().warning, 'Some stored entries could not be read.')
  assert.deepEqual(statuses, ['loading', 'error', 'loading', 'ready', 'closed', 'loading', 'ready'])
  stop()
})

test('closing and reopening the viewer fences earlier responses, and closing the source ignores in-flight results', async () => {
  const reads = []
  const source = new RealDiagnostics(() => new Promise((resolve, reject) => reads.push({ resolve, reject })))
  source.openLog()
  source.closeLog()
  source.openLog()
  reads[0].reject(new Error('Stale read'))
  await setImmediate()
  assert.equal(source.read().status, 'loading')
  reads[1].resolve({ path: '/local/error', content: 'New snapshot', warning: null })
  await setImmediate()
  assert.equal(source.read().content, 'New snapshot')
  source.closeLog()
  source.openLog()
  source.close()
  reads[2].resolve({ path: '/local/error', content: 'Ignored after close', warning: null })
  await setImmediate()
  source.openLog()
  assert.equal(reads.length, 3)
  assert.equal(source.read().status, 'closed')
})
