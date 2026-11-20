import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { EditorAttempts } from '../../apps/desktop/src/app/editor-attempts.ts'

test('late editor results stay in their Session and Retry uses the exact newest request', async () => {
  const calls = []
  const editors = new EditorAttempts(
    (request) => new Promise((resolve, reject) => calls.push({ request, resolve, reject }))
  )
  const exact = { path: './doc space/route:old#1.md ', line: 7, column: 2 }
  editors.open('a', { path: 'older.txt' })
  editors.open('b', { path: '/another/file' })
  editors.open('a', exact)
  exact.path = 'changed by caller'
  calls[1].resolve({ positionForwarded: false, notice: null })
  calls[2].reject('File unavailable from the real host')
  calls[0].resolve({ positionForwarded: true, notice: null })
  await setImmediate()
  assert.equal(editors.read('b').status, 'success')
  assert.equal(editors.read('a').status, 'error')
  assert.equal(editors.read('a').error, 'File unavailable from the real host')
  editors.retry('b')
  assert.equal(calls.length, 3)
  editors.retry('a')
  assert.deepEqual(calls[3].request, {
    sessionId: 'a',
    path: './doc space/route:old#1.md ',
    line: 7,
    column: 2
  })
  assert.equal(editors.read('a').status, 'pending')
  editors.remove('a')
  calls[3].resolve({ positionForwarded: false, notice: 'Position unavailable' })
  await setImmediate()
  assert.equal(editors.read('a'), undefined)
  editors.close()
  assert.equal(editors.read('b'), undefined)
})
