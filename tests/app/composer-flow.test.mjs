import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
/** @import { AttachmentTarget } from '../../apps/desktop/src/app-source/attachment-source.ts' */

const ready = (extra = {}) => ({ commandId: 'saved', accepted: true, sessionId: null, ...extra })

test('a pending send keeps drafts and receipts with its Session and leaves other Sessions free to send', async () => {
  /** @type {AttachmentTarget} */
  let target = { kind: 'session', id: 'first' }
  const resolvers = []
  const calls = []
  const flow = new ComposerFlow(
    {
      commandId: () => 'saved',
      submit: (command) => {
        calls.push(command)
        return new Promise((done) => {
          resolvers.push(done)
        })
      }
    },
    () => ({ target, beforeSend: () => undefined, firstMessageAccepted: () => assert.fail('not a first message') })
  )
  flow.setDraft('first draft')
  const pending = flow.send()
  assert.equal(flow.status().sending, true)
  // Within one Session the lock holds.
  await Promise.race([flow.send(), Promise.resolve()])
  assert.equal(calls.length, 1)

  target = { kind: 'session', id: 'second' }
  assert.equal(flow.status().sending, undefined)
  flow.setDraft('second draft')
  const second = flow.send()
  assert.deepEqual(calls, [
    { kind: 'sendMessage', commandId: 'saved', sessionId: 'first', text: 'first draft' },
    { kind: 'sendMessage', commandId: 'saved', sessionId: 'second', text: 'second draft' }
  ])
  resolvers[0](ready())
  await pending
  assert.equal(flow.status({ kind: 'session', id: 'first' }).sending, false)
  assert.equal(flow.status().sending, true)
  assert.equal(flow.readDraft({ kind: 'session', id: 'first' }), '')
  assert.equal(flow.readDraft({ kind: 'session', id: 'second' }), 'second draft')
  resolvers[1](ready())
  await second
  assert.equal(flow.readDraft({ kind: 'session', id: 'second' }), '')
  flow.close()
})

test('a late receipt does not restore a Session deleted during send', async () => {
  let resolve
  const flow = new ComposerFlow(
    {
      commandId: () => 'saved',
      submit: () =>
        new Promise((done) => {
          resolve = done
        })
    },
    () => ({ target: { kind: 'session', id: 'deleted' }, beforeSend: () => undefined, firstMessageAccepted: () => {} })
  )
  flow.setDraft('must not reappear')
  const pending = flow.send()
  flow.removeSession('deleted')
  resolve(ready())
  await pending
  assert.deepEqual(flow.read().drafts, {})
  flow.close()
})

test('a first-message receipt cannot clear identical text in a different launch draft', async () => {
  /** @type {AttachmentTarget} */
  let target = { kind: 'draft', id: 'project:old' }
  let resolve
  const flow = new ComposerFlow(
    {
      commandId: () => 'saved',
      submit: () =>
        new Promise((done) => {
          resolve = done
        })
    },
    () => ({ target, beforeSend: () => undefined, firstMessageAccepted: () => {} })
  )
  flow.setDraft('same text')
  const pending = flow.send()
  target = { kind: 'draft', id: 'project:new' }
  flow.setDraft('same text')
  resolve(ready({ sessionId: 'first-session' }))
  await pending
  assert.equal(flow.readDraft({ kind: 'draft', id: 'project:old' }), '')
  assert.equal(flow.readDraft(), 'same text')
  flow.close()
})
