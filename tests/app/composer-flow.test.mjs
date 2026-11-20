import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
/** @import { AttachmentTarget } from '../../apps/desktop/src/app-source/attachment-source.ts' */

const ready = (extra = {}) => ({ commandId: 'saved', accepted: true, sessionId: null, ...extra })

test('a pending send keeps drafts and receipts with the Session that submitted them', async () => {
  /** @type {AttachmentTarget} */
  let target = { kind: 'session', id: 'first' }
  let resolve
  const calls = []
  const flow = new ComposerFlow(
    {
      commandId: () => 'saved',
      submit: (command) => {
        calls.push(command)
        return new Promise((done) => {
          resolve = done
        })
      }
    },
    () => ({ target, beforeSend: () => undefined, firstMessageAccepted: () => assert.fail('not a first message') })
  )
  flow.setDraft('first draft')
  const pending = flow.send()
  assert.equal(flow.read().sending, true)
  target = { kind: 'session', id: 'second' }
  flow.setDraft('second draft')
  await flow.send()
  assert.deepEqual(calls, [{ kind: 'sendMessage', commandId: 'saved', sessionId: 'first', text: 'first draft' }])
  resolve(ready())
  await pending
  assert.equal(flow.read().sending, false)
  assert.equal(flow.readDraft({ kind: 'session', id: 'first' }), '')
  assert.equal(flow.readDraft({ kind: 'session', id: 'second' }), 'second draft')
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
