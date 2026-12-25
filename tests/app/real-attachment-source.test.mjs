import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { ComposerFlow } from '../../apps/desktop/src/app/composer-flow.ts'
import { RealAttachments } from '../../apps/desktop/src/real-source/attachment-source.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { AttachmentTarget, PreparedNativeSend } from '../../apps/desktop/src/app-source/attachment-source.ts' */
/** @import { MessageAttachment, MessageAttachmentContent } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {AttachmentTarget} */
const draft = { kind: 'draft', id: 'project:ledger' }
/** @type {AttachmentTarget} */
const other = { kind: 'draft', id: 'new' }
/** @type {AttachmentTarget} */
const session = { kind: 'session', id: 'saved' }
const text = new File(['fixture contents'], 'notes #1.txt', { type: 'text/plain' })
const path = '/private/fixture notes.txt'
/** @type {(id: string, name?: string) => MessageAttachment} */
const metadata = (id, name = text.name) => ({ id, name, kind: 'text', mimeType: 'text/plain', sizeBytes: 16 })
/** @type {(id: string) => MessageAttachmentContent} */
const reply = (id) => ({ attachment: metadata(id), dataBase64: 'Zml4dHVyZQ==', textPreview: 'fixture' })
const fixture = (overrides = {}, thumbnails = undefined) => {
  const calls = []
  let id = 0
  const source = new RealAttachments(
    {
      pick: async () => [path],
      listenDrag: async () => () => {},
      prepare: async (owner, input) => {
        calls.push(['prepare', owner, input])
        return metadata(`host-${calls.length}`)
      },
      remove: async (owner, identifier) => {
        calls.push(['remove', owner, identifier])
      },
      readDraft: async (owner, identifier) => {
        calls.push(['draft', owner, identifier])
        return reply(identifier)
      },
      listSent: async () => ({ entries: [], total: 0 }),
      readMessage: async (...args) => {
        calls.push(['message', ...args])
        return reply(args.at(-1))
      },
      readQueue: async (...args) => {
        calls.push(['queue', ...args])
        return reply(args.at(-1))
      },
      ...overrides
    },
    () => `client-${++id}`,
    thumbnails
  )
  return { source, calls }
}

test('a delayed picker result stays with the draft that opened it and a path retry requires another selection', async () => {
  let allow = false
  let picks = 0
  let reads = 0
  const { source } = fixture({
    pick: async () => {
      picks++
      return [path]
    },
    prepare: async (owner, input) => {
      assert.equal(owner, null)
      assert.deepEqual(input, { kind: 'selectedPath', path })
      reads++
      if (reads === 1) throw new Error('The selected file could not be opened.')
      return metadata('ready', 'fixture notes.txt')
    }
  })
  const ignored = await source.pick(draft, () => allow)
  assert.deepEqual(ignored.ids, [])
  assert.deepEqual(source.draft(draft), [])
  assert.equal(reads, 0)
  allow = true
  const {
    ids: [clientId]
  } = await source.pick(draft, () => allow)
  await setImmediate()
  assert.equal(source.draft(draft)[0].status, 'error')
  assert.deepEqual(source.draft(other), [])
  await source.retry(draft, clientId, () => allow)
  const sent = /** @type {Extract<PreparedNativeSend, { ready: true }>} */ (await source.prepareSend(draft, [clientId]))
  assert.deepEqual(sent.attachmentIds, ['ready'])
  assert.equal(picks, 3)
})

test('send preparation waits for its own exact inputs and consumes only those confirmed by the host', async () => {
  const pending = []
  const { source } = fixture({
    prepare: (owner, input) => new Promise((resolve, reject) => pending.push({ owner, input, resolve, reject }))
  })
  const { ids } = source.files(session, 'paste', [text])
  const captured = source.prepareSend(session, ids)
  const {
    ids: [newId]
  } = source.files(session, 'paste', [text])
  await setImmediate()
  assert.equal(pending.length, 2)
  assert.equal(pending[0].owner, session.id)
  assert.deepEqual(pending[0].input, { kind: 'bytes', name: text.name, dataBase64: 'Zml4dHVyZSBjb250ZW50cw==' })
  pending[0].resolve(metadata('host-original'))
  assert.deepEqual(await captured, { ready: true, attachmentIds: ['host-original'], clientIds: ids })
  source.consume(session, ids)
  assert.equal(source.draft(session)[0].id, newId)
  pending[1].reject(new Error('Unsupported input.'))
  assert.equal((await source.prepareSend(session, [newId])).ready, false)
  assert.equal(source.draft(session)[0].error, 'Unsupported input.')
})

test('late preparation is released for a removed draft and all preview routes preserve ownership', async () => {
  let resolve
  const { source, calls } = fixture({
    prepare: () =>
      new Promise((done) => {
        resolve = done
      })
  })
  const {
    ids: [id]
  } = source.files(session, 'paste', [text])
  await setImmediate()
  await source.remove(session, id)
  resolve(metadata('orphan'))
  await setImmediate()
  assert.deepEqual(calls, [['remove', 'saved', 'orphan']])
  assert.equal((await source.prepareSend(session, [id])).ready, false)
  assert.deepEqual(
    await source.preview({ kind: 'message', sessionId: 'saved', itemId: 'item', attachmentId: 'file' }),
    { text: 'fixture' }
  )
  await source.preview({ kind: 'queue', sessionId: 'saved', queuedMessageId: 'entry', attachmentId: 'file' })
  assert.deepEqual(calls.slice(1), [
    ['message', 'saved', 'item', 'file'],
    ['queue', 'saved', 'entry', 'file']
  ])
})

test('attachment-only Send waits for the capture and does not follow a changed draft', async () => {
  let target = draft
  let complete
  const calls = []
  const { source } = fixture({
    prepare: () =>
      new Promise((resolve) => {
        complete = resolve
      })
  })
  const flow = new ComposerFlow(
    {
      attachments: source,
      commandId: () => 'submit',
      submit: async (command) => {
        calls.push(command)
        return partialWire({ accepted: true, sessionId: 'new-session' })
      }
    },
    () => {
      const selectedTarget = target
      return {
        target,
        canSubmitDraft: () => target === selectedTarget,
        beforeSend: () => undefined,
        firstMessageAccepted: () => {}
      }
    }
  )
  flow.files('paste', [text])
  const sending = flow.send()
  await setImmediate()
  assert.equal(flow.status().sending, true)
  assert.deepEqual(calls, [])
  target = other
  flow.setDraft('keep this separate draft')
  complete(metadata('parent'))
  await sending
  // The refusal belongs to the draft that sent, not to the draft in view.
  assert.equal(flow.status().error, undefined)
  assert.match(flow.status(draft).error, /draft changed/)
  assert.deepEqual(calls, [])
  assert.equal(flow.readDraft(), 'keep this separate draft')
  assert.equal(source.draft(draft).length, 1)

  target = draft
  await flow.send()
  assert.deepEqual(calls, [
    {
      kind: 'submitAttachedMessage',
      commandId: 'submit',
      target: { kind: 'draft', expectedDraftRevision: null },
      text: '',
      attachmentIds: ['parent']
    }
  ])
  assert.deepEqual(source.draft(draft), [])
  flow.close()
})

test('an attached queue entry keeps captured settings and never uses the steering port', async () => {
  const modelSelection = { model: 'first', effort: 'medium', provider: 'codex' }
  let next = modelSelection
  let complete
  const { source } = fixture({
    prepare: () =>
      new Promise((resolve) => {
        complete = resolve
      })
  })
  const calls = []
  const flow = new ComposerFlow(
    {
      attachments: source,
      commandId: () => 'queued',
      submit: async (command) => {
        calls.push(command)
        return partialWire({ accepted: true, sessionId: session.id })
      },
      workControl: partialWire({
        read: () => partialWire({ sessions: { [session.id]: { next: { selection: next } } } }),
        steerCommand: () => assert.fail('attached input cannot steer'),
        queueCommand: () => assert.fail('attached input requires its own admission command')
      })
    },
    () => ({
      target: session,
      turnId: 'working',
      block: { kind: 'turn-working' },
      beforeSend: () => undefined,
      firstMessageAccepted: () => assert.fail('the Session already exists')
    })
  )
  flow.setDraft('follow up')
  flow.files('paste', [text])
  await flow.send('steer')
  assert.equal(flow.status().error, 'Image steering is unavailable for this turn.')
  assert.deepEqual(calls, [])
  const queuing = flow.send('queue', 'working', { stopping: true })
  await setImmediate()
  next = { ...next, model: 'later' }
  complete(metadata('attached-id'))
  await queuing
  assert.deepEqual(calls, [
    {
      kind: 'submitAttachedMessage',
      commandId: 'queued',
      target: { kind: 'queue', sessionId: session.id, modelSelection, stoppingTurnId: 'working' },
      text: 'follow up',
      attachmentIds: ['attached-id']
    }
  ])
  assert.equal(flow.readDraft(), '')
  assert.deepEqual(source.draft(session), [])
  flow.close()
})

const shot = (name) => new File(['png bytes'], name, { type: 'image/png' })
/** @type {(input: { name?: string }) => MessageAttachment} */
const preparedFor = (input) =>
  input.name?.endsWith('.png')
    ? { id: `host-${input.name}`, name: input.name, kind: 'image', mimeType: 'image/png', sizeBytes: 9 }
    : metadata(`host-${input.name}`, input.name)
/** Thumbnails the test finishes by hand, in any order, recording what was made and released. */
const heldThumbnails = () => {
  const made = []
  const revoked = []
  return {
    made,
    revoked,
    thumbnails: {
      // A held File is named; an image read back from the engine is its data URL.
      create: (image) =>
        new Promise((resolve, reject) =>
          made.push({ id: typeof image === 'string' ? image : image.name, image, resolve, reject })
        ),
      revoke: (url) => revoked.push(url)
    }
  }
}

test('ready draft images get one thumbnail each, in place, and release it when removed or sent', async () => {
  const held = heldThumbnails()
  const { source } = fixture({ prepare: async (_owner, input) => preparedFor(input) }, held.thumbnails)
  const { ids } = source.files(session, 'paste', [shot('first.png'), text, shot('second.png')])
  await setImmediate()
  const names = () => source.draft(session).map((item) => item.name)
  const pictures = () => source.draft(session).map((item) => item.thumbnailUrl)
  assert.deepEqual(names(), ['first.png', text.name, 'second.png'])
  assert.deepEqual(
    source.draft(session).map((item) => item.status),
    ['ready', 'ready', 'ready']
  )
  // A thumbnail still being made does not hold the message back.
  assert.equal((await source.prepareSend(session, ids)).ready, true)

  // One prepared image is decoded at a time, and only images ask for one.
  assert.deepEqual(
    held.made.map((item) => item.id),
    ['first.png']
  )
  held.made[0].resolve('blob:first')
  await setImmediate()
  assert.deepEqual(
    held.made.map((item) => item.id),
    ['first.png', 'second.png']
  )
  held.made[1].resolve('blob:second')
  await setImmediate()
  assert.deepEqual(names(), ['first.png', text.name, 'second.png'])
  assert.deepEqual(pictures(), ['blob:first', undefined, 'blob:second'])

  // Later changes to the draft reuse the thumbnails rather than making them again.
  source.files(session, 'paste', [text])
  await setImmediate()
  assert.equal(held.made.length, 2)
  assert.deepEqual(pictures(), ['blob:first', undefined, 'blob:second', undefined])

  await source.remove(session, ids[0])
  assert.deepEqual(held.revoked, ['blob:first'])
  assert.deepEqual(names(), [text.name, 'second.png', text.name])
  source.consume(session, ids.slice(1))
  assert.deepEqual(held.revoked, ['blob:first', 'blob:second'])
  source.close()
  assert.deepEqual(held.revoked, ['blob:first', 'blob:second'])
})

test('a pasted image the renderer holds makes its thumbnail without an engine read', async () => {
  const held = heldThumbnails()
  const { source, calls } = fixture(
    {
      // The engine may store an image other than the one pasted; that one is read back once.
      prepare: async (_owner, input) =>
        input.name === 'converted.png' ? { ...preparedFor(input), sizeBytes: 99 } : preparedFor(input),
      readDraft: async (owner, identifier) => {
        calls.push(['draft', owner, identifier])
        return {
          attachment: { ...preparedFor({ name: 'converted.png' }), sizeBytes: 99 },
          dataBase64: 'iVBORw0K',
          textPreview: null
        }
      }
    },
    held.thumbnails
  )
  const pasted = shot('pasted.png')
  source.files(session, 'paste', [pasted, shot('converted.png')])
  await setImmediate()
  assert.equal(held.made[0].image, pasted, 'the held File is the thumbnail source')
  held.made[0].resolve('blob:pasted')
  await setImmediate()
  assert.equal(held.made[1].image, 'data:image/png;base64,iVBORw0K')
  assert.deepEqual(
    calls.filter(([kind]) => kind === 'draft'),
    [['draft', session.id, 'host-converted.png']]
  )
  source.close()
})

test('a failed or unfinished thumbnail keeps the icon, sends the images in order and is released after Send', async () => {
  const held = heldThumbnails()
  const { source } = fixture({ prepare: async (_owner, input) => preparedFor(input) }, held.thumbnails)
  const calls = []
  const flow = new ComposerFlow(
    {
      attachments: source,
      commandId: () => 'submit',
      submit: async (command) => {
        calls.push(command)
        return partialWire({ accepted: true, sessionId: 'new-session' })
      }
    },
    () => ({
      target: draft,
      canSubmitDraft: () => true,
      beforeSend: () => undefined,
      firstMessageAccepted: () => {}
    })
  )
  flow.files('drop', [shot('broken.png'), shot('slow.png')])
  await setImmediate()
  held.made[0].reject(new Error('The image could not be decoded.'))
  await setImmediate()
  assert.equal(held.made.length, 2)
  assert.deepEqual(
    source.draft(draft).map((item) => [item.name, item.status, item.thumbnailUrl]),
    [
      ['broken.png', 'ready', undefined],
      ['slow.png', 'ready', undefined]
    ]
  )

  await flow.send()
  assert.deepEqual(
    calls.map((command) => command.attachmentIds),
    [['host-broken.png', 'host-slow.png']]
  )
  assert.deepEqual(source.draft(draft), [])
  // The thumbnail that finishes after Send is released at once and never shown.
  held.made[1].resolve('blob:slow')
  await setImmediate()
  assert.deepEqual(held.revoked, ['blob:slow'])
  assert.deepEqual(source.draft(draft), [])
  flow.close()
})

test('scrolling past a sent image releases its thumbnail even if decoding finishes later', async () => {
  const held = heldThumbnails()
  const { source } = fixture(
    {
      readMessage: async () => ({
        attachment: preparedFor({ name: 'chart.png' }),
        dataBase64: 'iVBORw0K',
        textPreview: null
      })
    },
    held.thumbnails
  )
  const target = /** @type {const} */ ({
    kind: 'message',
    sessionId: 'saved',
    itemId: 'item',
    attachmentId: 'host-chart.png'
  })
  const shown = []
  const leave = source.messageThumbnail(target, (url) => shown.push(url))
  await setImmediate()
  leave()
  const leaveAgain = source.messageThumbnail(target, (url) => shown.push(url))
  held.made[0].resolve('blob:late')
  await setImmediate()
  held.made[1].resolve('blob:current')
  await setImmediate()
  assert.deepEqual(shown, ['blob:current'])
  assert.deepEqual(held.revoked, ['blob:late'])
  leaveAgain()
  assert.deepEqual(held.revoked, ['blob:late', 'blob:current'])
  source.close()
})

test('a sent message gives copies to its draft or to one Send, and a failed copy leaves none behind', async () => {
  const files = [metadata('photo', 'a.txt'), metadata('sheet', 'b.txt')]
  const saved = (attachmentId) => ({ kind: 'savedMessage', itemId: 'item', attachmentId })
  let missing = true
  const { source, calls } = fixture({
    prepare: async (owner, input) => {
      calls.push(['prepare', owner, input])
      if (input.attachmentId === 'sheet' && missing) throw new Error('The saved attachment file is missing from disk.')
      return metadata(`copy-${input.attachmentId}`, 'a.txt')
    }
  })
  await assert.rejects(source.copySent('saved', 'item', files), /missing from disk/)
  assert.deepEqual(calls, [
    ['prepare', 'saved', saved('photo')],
    ['prepare', 'saved', saved('sheet')],
    ['remove', 'saved', 'copy-photo']
  ])
  assert.deepEqual(source.draft(session), [], 'a copy for one Send never shows in the draft')

  source.restoreSent('saved', 'item', files)
  await setImmediate()
  assert.deepEqual(
    source.draft(session).map(({ name, status }) => [name, status]),
    [
      ['a.txt', 'ready'],
      ['b.txt', 'error']
    ]
  )
  missing = false
  await source.retry(session, source.draft(session)[1].id, () => true)
  await setImmediate()
  const ids = source.draft(session).map(({ id }) => id)
  const prepared = await source.prepareSend(session, ids)
  assert.deepEqual(prepared.ready && prepared.attachmentIds, ['copy-photo', 'copy-sheet'])
})

test('a batch of pasted files bounds outstanding bodies and skips removed files before reading', async () => {
  const reads = []
  const pending = []
  const { source } = fixture({
    prepare: (owner, input) => new Promise((resolve, reject) => pending.push({ owner, input, resolve, reject }))
  })
  const files = Array.from({ length: 100 }, (_, index) => {
    const file = new File([String(index)], index + '.txt')
    const read = file.arrayBuffer.bind(file)
    file.arrayBuffer = () => {
      reads.push(index)
      return read()
    }
    return file
  })
  const { ids } = source.files(session, 'paste', files)
  await setImmediate()
  assert.deepEqual(reads, [0, 1], 'at most two file bodies are admitted before a host reply')
  let cancelled
  void source.prepareSend(session, [ids[2]]).then((result) => {
    cancelled = result
  })
  await source.remove(session, ids[2])
  await setImmediate()
  assert.equal(cancelled?.ready, false, 'removing a queued file promptly releases its captured Send')
  const captured = source.prepareSend(session, [ids[0], ids[3]])
  pending[1].reject(new Error('Unsupported input.'))
  await setImmediate()
  assert.deepEqual(reads, [0, 1, 3], 'failure frees a slot and a removed file is never read')
  pending[2].resolve(metadata('third'))
  pending[0].resolve(metadata('first'))
  assert.deepEqual(await captured, {
    ready: true,
    attachmentIds: ['first', 'third'],
    clientIds: [ids[0], ids[3]]
  })
  source.close()
  const started = reads.length
  for (const request of pending) request.resolve(metadata('late'))
  await setImmediate()
  assert.equal(reads.length, started, 'closing does not decode the remaining batch')
})
