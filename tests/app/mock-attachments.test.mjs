import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../apps/desktop/src/mock/mock-clock.ts'
import { MockAttachments } from '../../apps/desktop/src/mock/mock-attachments.ts'

const draft = { kind: 'draft', id: 'new' }
const session = { kind: 'session', id: 'new' }
const destination = { sessionId: 'session-1', turnId: 'turn-1', messageId: 'message-1' }
const text = (name, sample = 'mock sample') => ({ name, type: 'text/plain', size: 10, sample: { text: sample } })

function fixture() {
  const clock = new MockClock()
  let id = 0
  return { clock, attachments: new MockAttachments({ clock, id: () => `id-${++id}` }) }
}

test('select, drop and paste prepare independent drafts with original metadata and supplied previews', () => {
  const { clock, attachments } = fixture()
  const [image] = attachments.intake(draft, 'select', [
    { name: 'Photo.PNG', type: 'image/png', size: 237, sample: { imageDataUrl: 'data:image/png;base64,c2FtcGxl' } }
  ])
  const [pdf] = attachments.intake(draft, 'drop', [
    { name: 'Notes.pdf', type: 'application/pdf', size: 4096, sample: { text: 'supplied PDF sample' } }
  ])
  const [code] = attachments.intake(session, 'paste', [{ ...text('main.ts', 'const answer = 42'), type: '' }])
  assert.deepEqual(
    attachments.draft(draft).map((item) => item.status),
    ['preparing', 'preparing']
  )
  assert.deepEqual(attachments.admit(draft).blockingIds, [image, pdf])
  clock.advance(499)
  assert.equal(attachments.draft(session)[0].status, 'preparing')
  clock.advance(1)
  assert.deepEqual(
    attachments.draft(draft).map((item) => [item.id, item.origin, item.status]),
    [
      [image, 'select', 'ready'],
      [pdf, 'drop', 'ready']
    ]
  )
  assert.deepEqual(attachments.draft(draft)[0], {
    id: image,
    origin: 'select',
    name: 'Photo.PNG',
    type: 'image/png',
    size: 237,
    kind: 'image',
    status: 'ready',
    preview: { imageDataUrl: 'data:image/png;base64,c2FtcGxl' }
  })
  assert.equal(attachments.draft(draft)[1].preview.text, 'supplied PDF sample')
  assert.equal(attachments.draft(session)[0].id, code)
  assert.equal(attachments.draft(session)[0].preview.text, 'const answer = 42')
  attachments.remove(draft, image)
  assert.deepEqual(
    attachments.draft(draft).map((item) => item.id),
    [pdf]
  )
  assert.equal(attachments.draft(session)[0].id, code)
})

test('removal and retry fence stale preparation events', () => {
  const { clock, attachments } = fixture()
  const [removed, retried] = attachments.intake(draft, 'paste', [
    text('remove.txt'),
    { ...text('retry.txt', 'new sample'), profile: 'unreadable' }
  ])
  clock.advance(200)
  attachments.remove(draft, removed)
  attachments.setAttachmentProfile(draft, retried, 'ready')
  attachments.retry(draft, retried)
  clock.advance(300)
  assert.deepEqual(
    attachments.draft(draft).map((item) => [item.id, item.status]),
    [[retried, 'preparing']]
  )
  clock.advance(200)
  assert.deepEqual(
    attachments.draft(draft).map((item) => [item.id, item.status, item.preview.text]),
    [[retried, 'ready', 'new sample']]
  )
})

test('unreadable, unsupported and scanned inputs block admission without disturbing ready attachments', () => {
  const { clock, attachments } = fixture()
  const [ready, unreadable, unsupported, scanned, unknown] = attachments.intake(draft, 'select', [
    text('ready.md', 'hello'),
    { ...text('unreadable.txt'), profile: 'unreadable' },
    { ...text('unsupported.txt'), profile: 'unsupported' },
    { name: 'scan.pdf', type: 'application/pdf', size: 4, profile: 'scanned-document' },
    { name: 'slides.pptx', type: 'application/vnd.openxmlformats-officedocument.presentationml.presentation', size: 4 }
  ])
  clock.advance(500)
  const items = attachments.draft(draft)
  assert.equal(items[0].status, 'ready')
  assert.match(items[1].error, /could not be read/i)
  assert.match(items[2].error, /unsupported/i)
  assert.match(items[3].error, /ocr is not simulated/i)
  assert.match(items[4].error, /unsupported/i)
  assert.deepEqual(attachments.admit(draft).blockingIds, [unreadable, unsupported, scanned, unknown])
  attachments.setAttachmentProfile(draft, unreadable, 'ready')
  attachments.retry(draft, unreadable)
  attachments.remove(draft, unsupported)
  attachments.remove(draft, scanned)
  attachments.remove(draft, unknown)
  assert.equal(attachments.admit(draft).ready, false)
  clock.advance(500)
  const admission = attachments.admit(draft)
  assert.equal(admission.ready, true)
  assert.deepEqual(
    admission.snapshot.attachments.map((item) => item.id),
    [ready, unreadable]
  )
  assert.equal(attachments.read().saved.length, 0)
})

test('rejected sends keep the draft and acceptance saves the captured snapshot without overwriting later edits', () => {
  const { clock, attachments } = fixture()
  const [first, second] = attachments.intake(draft, 'select', [
    text('first.txt', 'first'),
    text('second.txt', 'second')
  ])
  clock.advance(500)
  const rejected = attachments.admit(draft).snapshot
  assert.deepEqual(attachments.settleSend(rejected.id, { accepted: false }), { accepted: false, saved: [] })
  assert.deepEqual(
    attachments.draft(draft).map((item) => item.id),
    [first, second]
  )
  assert.deepEqual(attachments.settleSend(rejected.id, { accepted: true, ...destination }), {
    accepted: false,
    saved: []
  })

  const admitted = attachments.admit(draft).snapshot
  admitted.attachments[0].name = 'external mutation.txt'
  attachments.remove(draft, first)
  attachments.retry(draft, second)
  const [later] = attachments.intake(draft, 'drop', [text('later.txt', 'later')])
  const settled = attachments.settleSend(admitted.id, { accepted: true, ...destination })
  assert.equal(settled.accepted, true)
  assert.deepEqual(
    settled.saved.map((item) => [item.draftAttachmentId, item.name, item.preview.text]),
    [
      [first, 'first.txt', 'first'],
      [second, 'second.txt', 'second']
    ]
  )
  assert.deepEqual(
    attachments.draft(draft).map((item) => [item.id, item.status]),
    [
      [second, 'preparing'],
      [later, 'preparing']
    ]
  )
  assert.deepEqual(attachments.savedForMessage(destination), settled.saved)
  assert.deepEqual(attachments.savedForMessage({ ...destination, messageId: 'different' }), [])
  assert.deepEqual(attachments.settleSend(admitted.id, { accepted: true, ...destination }), settled)
  assert.equal(attachments.read().saved.length, 2)
  clock.advance(500)
  assert.deepEqual(
    attachments.draft(draft).map((item) => item.status),
    ['ready', 'ready']
  )
  assert.deepEqual(
    attachments.savedForMessage(destination).map((item) => [item.type, item.size]),
    [
      ['text/plain', 10],
      ['text/plain', 10]
    ]
  )
})

test('accepted send consumes only unchanged captured items and ties saved items to the complete destination', () => {
  const { clock, attachments } = fixture()
  const [first] = attachments.intake(session, 'select', [
    {
      name: 'Report.docx',
      type: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
      size: 9000,
      sample: { text: 'supplied document sample' }
    }
  ])
  clock.advance(500)
  const snapshot = attachments.admit(session).snapshot
  assert.equal(attachments.settleSend(snapshot.id, { accepted: true, ...destination, messageId: '' }), undefined)
  assert.equal(attachments.draft(session).length, 1)
  const result = attachments.settleSend(snapshot.id, { accepted: true, ...destination })
  assert.deepEqual(attachments.draft(session), [])
  assert.deepEqual(
    result.saved.map((item) => [item.draftAttachmentId, item.sessionId, item.turnId, item.messageId]),
    [[first, destination.sessionId, destination.turnId, destination.messageId]]
  )
  assert.equal(attachments.savedForMessage(destination)[0].preview.text, 'supplied document sample')
  assert.deepEqual(attachments.savedForMessage({ ...destination, turnId: 'other' }), [])
})

test('editor failure and retry retain the exact target, use the current preference, and fence old attempts', () => {
  const { clock, attachments } = fixture()
  const target = { path: '/mock/project files/a:b.ts', line: 42, column: 7 }
  const expected = { ...target }
  attachments.setEditorPreference('vscode')
  attachments.setEditorProfile('unavailable')
  attachments.openEditor(target)
  target.path = ''
  assert.equal(attachments.read().editor.attempt.status, 'pending')
  clock.advance(500)
  assert.equal(attachments.read().editor.attempt.status, 'error')
  assert.match(attachments.read().editor.attempt.error, /unavailable/i)
  assert.deepEqual(attachments.read().editor.attempt.target, expected)
  assert.equal(attachments.read().editor.attempt.editor, 'vscode')
  attachments.setEditorProfile('ready')
  attachments.setEditorPreference('cursor')
  attachments.retryEditor()
  clock.advance(250)
  attachments.setEditorProfile('unavailable')
  attachments.retryEditor()
  clock.advance(250)
  assert.equal(attachments.read().editor.attempt.status, 'pending')
  clock.advance(250)
  assert.equal(attachments.read().editor.attempt.status, 'error')
  attachments.setEditorProfile('ready')
  attachments.retryEditor()
  clock.advance(500)
  assert.deepEqual(attachments.read().editor.attempt.target, expected)
  assert.equal(attachments.read().editor.attempt.editor, 'cursor')
  assert.equal(attachments.read().editor.attempt.status, 'success')
})

test('closing fences pending simulations and prevents new captures or changes', () => {
  const { clock, attachments } = fixture()
  attachments.intake(draft, 'select', [text('pending.txt')])
  attachments.openEditor({ path: 'src/main.rs', line: 4 })
  const state = structuredClone(attachments.read())
  attachments.close()
  clock.advance(500)
  attachments.intake(draft, 'paste', [text('later.txt')])
  attachments.remove(draft, state.drafts[JSON.stringify(['draft', 'new'])][0].id)
  attachments.setEditorPreference('cursor')
  assert.equal(attachments.admit(draft).ready, false)
  assert.deepEqual(attachments.read(), state)
})
