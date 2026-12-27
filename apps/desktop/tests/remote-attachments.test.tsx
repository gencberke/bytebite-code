import assert from 'node:assert/strict'
import { resolveObjectURL } from 'node:buffer'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { ComposerFlow } from '../src/app/composer-flow'
import type { AttachmentDragEvent } from '../src/app-source/attachment-source'
import { createMessageAttachments } from '../src/remote-source/message-attachments'

const draft = { kind: 'draft', id: 'new' } as const
const session = { kind: 'session', id: 'new' } as const

test('the composer keeps selected, pasted and dropped Files until the host accepts the message', async (t) => {
  const { window } = new JSDOM('', { url: 'https://example.invalid' })
  const { document } = window
  const previous = ['window', 'document'].map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
  Object.defineProperty(globalThis, 'window', { configurable: true, value: window })
  Object.defineProperty(globalThis, 'document', { configurable: true, value: document })
  const attachments = createMessageAttachments()
  const sent: File[][] = []
  const flow = new ComposerFlow(
    {
      attachments: attachments.source,
      draftScope: 'one-grant',
      commandId: () => crypto.randomUUID(),
      async submit(command) {
        assert.equal(command.kind, 'submitAttachedMessage')
        assert.equal(command.target.kind, 'draft')
        sent.push(attachments.files(command.attachmentIds, null))
        const accepted = sent.length > 1
        return {
          commandId: command.commandId,
          sessionId: accepted ? 'created' : null,
          turnId: null,
          projectId: null,
          accepted,
          error: accepted ? null : 'Refused'
        }
      }
    },
    () => ({ target: draft, beforeSend() {}, firstMessageAccepted() {} })
  )
  t.after(() => {
    flow.close()
    attachments.close()
    window.close()
    for (const [key, value] of previous) {
      if (value) Object.defineProperty(globalThis, key, value)
      else Reflect.deleteProperty(globalThis, key)
    }
  })
  const input = () => {
    const picker = document.querySelector<HTMLInputElement>('input[type="file"][multiple]')
    assert.ok(picker)
    return picker
  }
  const choose = (...files: File[]) => {
    const picker = input()
    Object.defineProperty(picker, 'files', { value: files })
    picker.dispatchEvent(new window.Event('change'))
  }
  const a = new File(['Private text'], 'same.txt', { type: 'text/plain' })
  const b = new File(['Other text'], 'same.txt')
  const c = new File(['Drop'], 'drop.txt')
  const stale = attachments.source.pick(draft, () => false)
  choose(b)
  assert.deepEqual((await stale).ids, [])
  const picking = flow.pick()
  choose(a, b)
  await picking
  flow.files('paste', [c])
  flow.files('drop', [b])
  assert.deepEqual(
    flow.draftAttachments.map((item) => item.origin),
    ['select', 'select', 'paste', 'drop']
  )
  await attachments.source.remove(draft, flow.draftAttachments[1]!.id)
  await flow.send()
  assert.equal(flow.status().error, 'Refused')
  assert.equal(flow.draftAttachments.length, 3)
  assert.equal(
    (await attachments.source.preview({ kind: 'draft', target: draft, attachmentId: flow.draftAttachments[0]!.id }))
      .text,
    'Private text'
  )
  await flow.send()
  assert.equal(sent.length, 2)
  for (const files of sent) {
    assert.equal(files.length, 3)
    assert.equal(files[0], a)
    assert.equal(files[1], c)
    assert.equal(files[2], b)
  }
  assert.deepEqual(flow.draftAttachments, [])
  const pending = flow.pick()
  attachments.close()
  await pending
  assert.equal(document.querySelector('input'), null)
})

test('a failed remote fork keeps the original file and text ready for the next send', async (t) => {
  const attachments = createMessageAttachments()
  const file = new File(['notes'], 'notes.txt')
  const sent: File[] = []
  const flow = new ComposerFlow(
    {
      attachments: attachments.source,
      draftScope: 'fork-grant',
      commandId: () => crypto.randomUUID(),
      async submit(command) {
        assert.equal(command.kind, 'submitAttachedMessage')
        assert.deepEqual(command.target, { kind: 'session', sessionId: session.id })
        assert.equal(command.text, 'Use my notes')
        sent.push(...attachments.files(command.attachmentIds, session.id))
        return {
          commandId: command.commandId,
          sessionId: session.id,
          turnId: 'turn-' + sent.length,
          projectId: null,
          accepted: true,
          error: null
        }
      }
    },
    () => ({
      target: session,
      beforeSend() {},
      firstMessageAccepted() {},
      waitForFork: async (turnId) => (turnId === 'turn-1' ? 'failed-message' : undefined)
    })
  )
  t.after(() => {
    flow.close()
    attachments.close()
  })
  flow.setDraft('Use my notes')
  flow.files('paste', [file])
  await flow.send()
  assert.equal(sent.length, 1)
  assert.equal(flow.readDraft(), 'Use my notes')
  assert.equal(flow.draftAttachments[0]?.status, 'ready')
  await flow.send()
  assert.equal(sent.length, 2)
  assert.equal(sent[0], file)
  assert.equal(sent[1], file)
  assert.deepEqual(flow.draftAttachments, [])
  assert.ok(!flow.readDraft())
})

test('only the active composer takes a native drop and keeps its files local until Send', async (t) => {
  const reads: number[][] = []
  let drag: ((event: AttachmentDragEvent) => void) | undefined
  const attachments = createMessageAttachments({
    async listenDrag(listener) {
      drag = listener
      return () => {
        drag = undefined
      }
    },
    async take(id, index, remaining) {
      reads.push([id, index, remaining])
      return new Uint8Array([index]).buffer
    }
  })
  let current = true
  let active = false
  const sent: File[] = []
  const flow = new ComposerFlow(
    {
      attachments: attachments.source,
      draftScope: 'native-drop',
      commandId: () => crypto.randomUUID(),
      async submit(command) {
        assert.equal(command.kind, 'submitAttachedMessage')
        sent.push(...attachments.files(command.attachmentIds, session.id))
        return {
          commandId: command.commandId,
          sessionId: session.id,
          turnId: 'sent',
          projectId: null,
          accepted: true,
          error: null
        }
      }
    },
    () => ({ target: session, beforeSend() {}, firstMessageAccepted() {}, isCurrent: () => current })
  )
  t.after(() => {
    flow.close()
    attachments.close()
  })
  const release = flow.listenDrag(() => active)
  await Promise.resolve()
  assert.ok(drag)
  drag({ kind: 'enter', id: 1 })
  active = true
  drag({ kind: 'drop', id: 1, paths: ['ignored.txt'] })
  drag({ kind: 'enter', id: 2 })
  current = false
  drag({ kind: 'drop', id: 2, paths: ['obsolete.txt'] })
  current = true
  assert.equal(reads.length, 0)
  assert.equal(attachments.source.paths(session, 'drop', ['/arbitrary']).ids.length, 0)
  drag({ kind: 'enter', id: 3 })
  drag({ kind: 'drop', id: 3, paths: ['same.txt', 'same.txt'] })
  const ids = flow.draftAttachments.map((item) => item.id)
  assert.equal(ids.length, 2)
  assert.ok((await attachments.source.prepareSend(session, ids)).ready)
  const budget = 80 * 1024 * 1024
  assert.deepEqual(reads, [
    [3, 0, budget],
    [3, 1, budget - 1]
  ])
  assert.equal(sent.length, 0)
  await flow.send()
  assert.deepEqual(
    sent.map((file) => file.name),
    ['same.txt', 'same.txt']
  )
  assert.deepEqual(await Promise.all(sent.map(async (file) => new Uint8Array(await file.arrayBuffer())[0])), [0, 1])
  release()
  assert.equal(drag, undefined)
})

test('files and previews belong to their exact grant and target, in captured order', async (t) => {
  const first = createMessageAttachments()
  const second = createMessageAttachments()
  t.after(first.close)
  t.after(second.close)
  const image = new File(['image'], 'photo.png', { type: 'image/png' })
  const text = new File(['hello'], 'file')
  assert.deepEqual(first.source.paths(session, 'drop', ['/untouched']).ids, [])
  const { ids } = first.source.files(session, 'drop', [image, text])
  const ready = await first.source.prepareSend(session, ids.toReversed())
  assert.ok(ready.ready)
  const files = first.files(ready.attachmentIds, session.id)
  assert.equal(files[0], text)
  assert.equal(files[1], image)
  assert.throws(() => first.files(ready.attachmentIds, null))
  assert.throws(() => first.files(ready.attachmentIds, 'another'))
  assert.throws(() => second.files(ready.attachmentIds, session.id))
  assert.throws(() => first.files([...ready.attachmentIds, ...ready.attachmentIds], session.id))
  const target = { kind: 'draft', target: session, attachmentId: ids[0]! } as const
  await assert.rejects(first.source.preview({ ...target, target: draft }))
  const { imageDataUrl: url } = await first.source.preview(target)
  assert.ok(url && resolveObjectURL(url))
  first.source.consume(session, [ids[0]!])
  assert.equal(resolveObjectURL(url), undefined)
  assert.throws(() => first.files(ready.attachmentIds, session.id))
  assert.equal(first.files([ready.attachmentIds[0]!], session.id)[0], text)
  first.source.removeSession(session.id)
  assert.throws(() => first.files([ready.attachmentIds[0]!], session.id))
  await assert.rejects(first.source.listSent(session.id, 0))
})

test('remote drafts refuse nonportable names before a send or a desktop file read', async (t) => {
  let reads = 0
  const { source, close } = createMessageAttachments({
    async listenDrag() {
      return () => {}
    },
    async take() {
      reads++
      return new ArrayBuffer(1)
    }
  })
  t.after(close)
  const valid = new File(['data'], 'ğ'.repeat(125) + 'a.txt')
  const keep = source.files(draft, 'drop', [valid])
  assert.equal(keep.ids.length, 1)
  for (const name of ['a\\b.txt', 'a/b', ' \t', 'line\nbreak', '\u0085', 'ğ'.repeat(128)]) {
    const result = source.files(draft, 'paste', [valid, new File(['data'], name)])
    assert.match(result.reason ?? '', /valid name/)
    assert.deepEqual(result.ids, [])
  }
  assert.deepEqual(
    source.draft(draft).map((item) => item.id),
    keep.ids
  )
  assert.ok((await source.prepareSend(draft, keep.ids)).ready)
  const dropped = source.paths(session, 'drop', ['a\\b.txt'], 7)
  const send = await source.prepareSend(session, dropped.ids)
  assert.equal(send.ready, false)
  assert.equal(reads, 0)
})

test('each draft enforces count, file and total size limits before reading content', async (t) => {
  const { source, close } = createMessageAttachments()
  t.after(close)
  const MiB = 1024 * 1024
  const file = (size: number) =>
    Object.defineProperties(new File(['a'], 'upload'), {
      size: { value: size },
      arrayBuffer: { value: () => assert.fail('preparation must leave the original File untouched') }
    })
  const add = (...files: File[]) => source.files(draft, 'paste', files)
  assert.match(add(file(0)).reason!, /empty/)
  assert.match(add(file(50 * MiB + 1)).reason!, /50 MiB/)
  const { ids } = add(file(50 * MiB))
  assert.match(add(file(30 * MiB + 1)).reason!, /80 MiB/)
  const rest = add(file(30 * MiB))
  assert.ok((await source.prepareSend(draft, [...ids, ...rest.ids])).ready)
  assert.equal(source.draft(draft).length, 2)
  assert.equal(source.files(session, 'drop', Array<File>(100).fill(file(1))).ids.length, 100)
  assert.match(source.files(session, 'drop', [file(1)]).reason!, /100/)
  close()
  assert.deepEqual(source.draft(draft), [])
})
