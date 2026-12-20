import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
/** @import { AttachmentTarget } from '../../apps/desktop/src/app-source/attachment-source.ts' */

const ready = (extra = {}) => ({
  commandId: 'saved',
  accepted: true,
  sessionId: null,
  projectId: null,
  turnId: null,
  error: null,
  ...extra
})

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

test('editing an old draft preserves the others across restart and subsequent edits only write that target', async (t) => {
  const oldKey = 'sphyrna.composerDrafts.v1'
  const first = JSON.stringify(['session', 'one'])
  const other = JSON.stringify(['session', 'two'])
  const large = 'saved text '.repeat(10000)
  const values = new Map([[oldKey, JSON.stringify({ [first]: 'draft', [other]: large })]])
  const writes = []
  let splitFits = false
  const localStorage = {
    get length() {
      return values.size
    },
    key: (index) => [...values.keys()][index] ?? null,
    getItem: (key) => values.get(key) ?? null,
    setItem(key, value) {
      if (!splitFits && key !== oldKey) throw new Error('quota exceeded')
      values.set(key, value)
      writes.push(value)
    },
    removeItem: (key) => values.delete(key)
  }
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { configurable: true, value: { localStorage } })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else delete globalThis.window
  })
  /** @type {AttachmentTarget} */
  const target = { kind: 'session', id: 'one' }
  const context = () => ({
    target,
    beforeSend() {},
    firstMessageAccepted() {}
  })
  const flow = () => new ComposerFlow({ commandId: () => 'send', submit: async () => ready() }, context)
  let composer = flow()
  assert.equal(composer.readDraft(), 'draft')
  composer.setDraft('edited next to the quota')
  composer.close()
  composer = flow()
  assert.equal(composer.readDraft(), 'edited next to the quota')
  splitFits = true
  composer.setDraft('new draft')
  writes.length = 0
  composer.setDraft('new draft!')
  assert.deepEqual(writes, ['new draft!'])
  composer.close()
  composer = flow()
  assert.equal(composer.readDraft(), 'new draft!')
  assert.equal(composer.readDraft({ kind: 'session', id: 'two' }), large)
  await composer.send()
  composer.removeSession('two')
  composer.close()
  assert.deepEqual(flow().read().drafts, {})
})

test('diff snapshots stay with a saved Session draft through queue edits, navigation and in-flight edits', async () => {
  const review = {
    path: 'src/notes\\..\\code.ts',
    layer: 'staged',
    sectionIndex: 0,
    label: '+1',
    diff: '@@ -0,0 +1,1 @@\n+one',
    comment: 'Check this'
  }
  /** @type {AttachmentTarget} */
  let target = { kind: 'draft', id: 's' }
  let resolve
  let archived = false
  const calls = []
  const flow = new ComposerFlow(
    {
      commandId: () => 'send',
      submit: (command) => {
        calls.push(command)
        return new Promise((done) => {
          resolve = done
        })
      }
    },
    () => ({ target, archived, beforeSend() {}, firstMessageAccepted() {} })
  )
  assert.equal(flow.addComment('s', review), false)
  target = { kind: 'session', id: 's' }
  assert.equal(flow.addComment('elsewhere', review), false)
  assert.equal(flow.addComment('s', { ...review, path: '../private' }), false)
  assert.equal(flow.addComment('s', review), true)
  assert.deepEqual(flow.savedSessionIds(), ['s'])
  archived = true
  assert.equal(flow.addComment('s', review), false)
  flow.removeComment(0)
  assert.deepEqual(flow.readComments(), [review])
  archived = false
  flow.setDraft('Read this')
  flow.beginEdit('s', { id: 'other', text: 'Queued text' })
  assert.equal(flow.addComment('s', review), false)
  assert.deepEqual(flow.readComments(), [])
  flow.removeComment(0)
  await flow.send()
  assert.equal(calls.length, 0)
  flow.cancelEdit()
  assert.deepEqual(flow.readComments(), [review])
  const pending = flow.send()
  assert.equal(flow.addComment('s', review), false)
  flow.removeComment(0)
  flow.setDraft('Changed while sending')
  target = { kind: 'session', id: 'other' }
  assert.deepEqual(flow.readComments(), [])
  assert.equal(flow.addComment('s', review), false)
  resolve(ready())
  await pending
  assert.equal(calls[0].sessionId, 's')
  assert.match(calls[0].text, /^Read this\n\nReview comments/)
  target = { kind: 'session', id: 's' }
  assert.deepEqual(flow.readComments(), [review])
  assert.equal(flow.readDraft(), 'Changed while sending')
  flow.removeSession('s')
  assert.deepEqual(flow.readComments(), [])
  assert.deepEqual(flow.savedSessionIds(), [])
  flow.close()
})
