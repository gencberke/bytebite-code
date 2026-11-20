import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../../../apps/desktop/src/mock/history-reader.ts'

function fixture() {
  const world = new MockWorld(72, 'ready', 'm1')
  const session = [...world.sessions.values()][0]
  return { world, session, reader: createMockHistoryReader(world) }
}
/** @import { HistoryWindow } from '../../../apps/desktop/src/generated/contracts.ts' */
/** @type {HistoryWindow} */
const first = { kind: 'first' }
/** @type {HistoryWindow} */
const latest = { kind: 'latest' }
const expectCode = (code) => (error) => error.code === code

test('turn windows are bounded, ordered and do not mutate the world', async () => {
  const { world, session, reader } = fixture()
  const before = structuredClone(world.snapshot())
  const page = await reader.turns(session.id, latest)
  assert.equal(page.entries.length, 3)
  assert.ok(page.hasOlder)
  const older = await reader.turns(session.id, { kind: 'before', cursor: page.beforeCursor })
  assert.equal(older.entries.length, 1)
  assert.ok(older.entries[0].position < page.entries[0].position)
  assert.deepEqual(world.snapshot(), before)
  await assert.rejects(reader.items(session.id, 'missing', 'all', first), expectCode('entityNotFound'))
  await assert.rejects(reader.turns('missing', first), expectCode('sessionNotFound'))
  world.close()
})

test('nested page and scalar text bounds preserve scoped revisions', async () => {
  const { world, session, reader } = fixture()
  const turn = session.turns.at(-1)
  const template = session.items.find((row) => row.turnId === turn.id)
  for (let i = 0; i < 140; i++)
    session.items.push({ ...template, id: `large-${i}`, position: 1000 + i, text: 'é😀'.repeat(20000) })
  const page = await reader.items(session.id, turn.id, 'all', latest)
  assert.ok(page.entries.length <= 100)
  assert.ok(Buffer.byteLength(JSON.stringify(page)) <= 256 * 1024)
  const descriptor = page.entries.at(-1).text
  assert.ok(Buffer.byteLength(descriptor.preview) <= 512)
  const chunk = await reader.text(session.id, descriptor.textRef, { kind: 'head' })
  assert.ok(Buffer.byteLength(chunk.text) <= 65536)
  assert.equal(chunk.text, session.items.at(-1).text.slice(0, chunk.text.length))
  assert.ok(!chunk.text.includes('\ufffd'))
  session.title = 'unrelated change'
  const same = await reader.items(session.id, turn.id, 'all', latest)
  assert.equal(same.entries.at(-1).text.textRef.revision, descriptor.textRef.revision)
  session.items.at(-1).text += '!'
  await assert.rejects(reader.text(session.id, descriptor.textRef, { kind: 'head' }), expectCode('staleContent'))
  await assert.rejects(
    reader.items(session.id, turn.id, 'notices', { kind: 'before', cursor: page.beforeCursor }),
    expectCode('invalidCursor')
  )
  world.simulateRestart()
  await assert.rejects(
    reader.turns(session.id, { kind: 'before', cursor: page.beforeCursor }),
    expectCode('expiredCursor')
  )
  world.close()
})

test('questions expose full pending action and bounded terminal answers', async () => {
  const { world, reader } = fixture()
  const receipt = await world.submit({
    kind: 'startSession',
    commandId: 'start',
    text: 'question test',
    expectedDraftRevision: null
  })
  const id = receipt.sessionId
  const turnId = receipt.turnId
  world.conversation.ask(id, turnId)
  const pending = (await reader.control(id)).pendingRequests.find((r) => r.question)
  assert.ok(pending.question.questions.length > 0)
  const control = await reader.control(id)
  assert.equal('items' in control.summary, false)
  assert.equal('turns' in control.summary, false)
  assert.equal('requests' in control.summary, false)
  const q = world.conversation.read().questions.find((r) => r.id === pending.id)
  const answers = q.questions.map((question) => ({
    questionId: question.id,
    optionIds: [question.options[0].id],
    text: ''
  }))
  assert.equal((await world.conversation.answer(q.id, answers, 'answer')).accepted, true)
  world.clock.advance(500)
  const history = (await reader.requests(id, turnId, first)).entries.find((r) => r.id === q.id)
  assert.equal(history.status, 'resolved')
  assert.equal(history.hasAnswers, true)
  assert.ok(!(await reader.control(id)).pendingRequests.some((r) => r.id === q.id))
  const parts = await reader.questions(id, q.id, first)
  assert.equal(parts.entries.length, q.questions.length)
  assert.equal(parts.entries[0].selectionCount, 1)
  const labels = await reader.selections(id, q.id, parts.entries[0].id, first)
  assert.equal(labels.entries[0].label.preview, q.questions[0].options[0].label)
  world.conversation.ask(id, turnId)
  const unanswered = world.conversation.read().questions.at(-1)
  world.conversation.expire(turnId)
  const expired = (await reader.requests(id, turnId, first)).entries.find((r) => r.id === unanswered.id)
  assert.equal(expired.hasAnswers, false)
  assert.equal((await reader.questions(id, unanswered.id, first)).entries.length, 0)
  const session = world.sessions.get(id)
  session.turns = session.turns.filter((turn) => turn.id !== turnId)
  await assert.rejects(reader.questions(id, q.id, first), expectCode('entityNotFound'))
  world.close()
})

test('file-list replacements invalidate references and cursors', async () => {
  const { world, session, reader } = fixture()
  const item = session.items[0]
  item.work = { title: 'edit', status: 'succeeded', output: '', outputDroppedBytes: 0, changes: [] }
  item.work.changes = Array.from({ length: 101 }, (_, i) => ({ path: `file-${i}`, change: 'modify', diff: `+${i}` }))
  const page = await reader.changes(session.id, item.id, first)
  assert.equal(page.entries.length, 100)
  assert.ok(page.hasNewer)
  const ref = page.entries[0].diff.textRef
  item.work.changes.reverse()
  await assert.rejects(reader.text(session.id, ref, { kind: 'head' }), expectCode('staleContent'))
  await assert.rejects(
    reader.changes(session.id, item.id, { kind: 'after', cursor: page.afterCursor }),
    expectCode('staleContent')
  )
  world.close()
})

test('embedded questions preserve resolved partial answers and original selection identity', async () => {
  const { world, session, reader } = fixture()
  const turn = session.turns.at(-1)
  const question = (id) => ({ id, prompt: id, options: [], multiSelect: false, allowFreeText: true, optional: true })
  session.requests.push({
    id: 'mock-72-9000',
    turnId: turn.id,
    providerReference: '',
    itemId: null,
    title: 'Question',
    subject: '',
    isCommand: false,
    reason: '',
    scope: '',
    details: '',
    options: [],
    status: 'resolved',
    selectedOption: 'missing',
    responseSubmitted: false,
    uncertain: false,
    question: { questions: [question('a'), question('b')], answers: [{ questionId: 'a', optionIds: [], text: '' }] }
  })
  const row = (await reader.requests(session.id, turn.id, first)).entries.find((entry) => entry.id === 'mock-72-9000')
  assert.equal(row.isQuestion, true)
  assert.equal(row.hasSelectedOption, true)
  assert.equal(row.selectedOptionLabel, null)
  const parts = (await reader.questions(session.id, row.id, first)).entries
  assert.equal(parts.length, 2)
  assert.equal(parts[0].skipped, true)
  assert.equal(parts[0].freeText.complete, true)
  assert.equal(parts[0].freeText.preview, '')
  assert.equal(parts[1].skipped, true)
  assert.equal(parts[1].freeText, null)
  const empty = await reader.text(session.id, parts[0].freeText.textRef, { kind: 'head' })
  assert.equal(empty.text, '')
  const request = session.requests.at(-1)
  request.question.answers = []
  const resolvedEmpty = (await reader.questions(session.id, row.id, first)).entries
  assert.equal(resolvedEmpty.length, 2)
  assert.ok(resolvedEmpty.every((part) => part.skipped && part.freeText === null))
  request.status = 'cancelled'
  request.question.answers = [{ questionId: 'a', optionIds: [], text: 'partial' }]
  const partial = (await reader.questions(session.id, row.id, first)).entries
  assert.equal(partial[0].skipped, false)
  assert.equal(partial[0].freeText.preview, 'partial')
  assert.equal(partial[1].skipped, true)
  world.close()
})

test('around text retains an offset inside a multibyte scalar', async () => {
  const { world, session, reader } = fixture()
  const item = session.items[0]
  item.text = '😀' + 'a'.repeat(70000)
  const page = await reader.items(session.id, item.turnId, 'all', first)
  const descriptor = page.entries.find((entry) => entry.id === item.id).text
  const chunk = await reader.text(session.id, descriptor.textRef, { kind: 'around', byteOffset: '1' })
  assert.ok(Number(chunk.startByte) <= 1 && Number(chunk.endByte) > 1)
  assert.ok(chunk.text.startsWith('😀'))
  assert.ok(Buffer.byteLength(chunk.text) <= 65536)
  world.close()
})

test('turn unfinished flag counts every unfinished item kind', async () => {
  const { world, session, reader } = fixture()
  const turn = session.turns.at(-1)
  const item = session.items.find((row) => row.turnId === turn.id)
  session.items.push({ ...item, id: 'incomplete-tool', kind: 'tool', completed: false, position: 99999 })
  const overview = (await reader.turns(session.id, latest)).entries.find((row) => row.id === turn.id)
  assert.equal(overview.hasUnfinishedContent, true)
  assert.equal(overview.hasUnfinishedMessageContent, false)
  session.items.push({ ...item, id: 'incomplete-reasoning', kind: 'reasoning', completed: false, position: 100000 })
  assert.equal(
    (await reader.turns(session.id, latest)).entries.find((row) => row.id === turn.id).hasUnfinishedMessageContent,
    true
  )
  world.close()
})
