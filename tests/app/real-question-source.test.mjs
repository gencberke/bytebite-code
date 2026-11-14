import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createRealConversationSource } from '../../apps/desktop/src/real-source/conversation-source.ts'

const questions = [
  {
    id: 'opaque-question',
    header: 'Choose',
    prompt: 'Which one?',
    options: [{ id: 'opaque-option', label: 'One', description: 'First' }],
    multiSelect: false,
    allowFreeText: true,
    optional: false
  }
]
const answers = [{ questionId: 'opaque-question', optionIds: ['opaque-option'], text: '' }]
const request = (patch = {}) => ({
  id: 'request-1',
  turnId: 'turn-1',
  providerReference: 'provider-reference',
  itemId: null,
  title: 'Choose',
  subject: '',
  isCommand: false,
  reason: '',
  scope: '',
  details: '',
  options: [],
  status: 'pending',
  selectedOption: null,
  responseSubmitted: false,
  uncertain: false,
  question: { questions, answers: null },
  ...patch
})
const detail = (sequence, requests) => ({ sequence, session: { id: 'session-1', requests } })
const changed = (sequence, value) => ({
  sequence,
  update: { kind: 'requestChanged', sessionId: 'session-1', request: value }
})
const receipt = (command, accepted = true) => ({
  commandId: command.commandId,
  sessionId: command.sessionId,
  turnId: 'turn-1',
  projectId: null,
  accepted,
  error: accepted ? null : 'Answer rejected'
})

test('engine data alone determines question lifecycle, answers and uncertainty', async () => {
  const commands = []
  let resolve
  const source = createRealConversationSource((command) => {
    commands.push(command)
    return new Promise((complete) => (resolve = complete))
  })
  source.detail(detail(5, [request(), request({ id: 'approval', question: null })]))
  const initial = source.read().questions[0]
  assert.deepEqual(initial, {
    id: 'request-1',
    sessionId: 'session-1',
    turnId: 'turn-1',
    questions,
    answers: [],
    status: 'pending',
    submitting: false,
    uncertain: false,
    canCancel: false
  })
  assert.deepEqual(source.read().progress, {})
  const first = source.answer(initial.id, answers, 'command-1')
  const duplicate = source.answer(initial.id, answers, 'command-1')
  assert.equal((await source.answer(initial.id, answers, 'competing')).accepted, false)
  assert.equal(commands.length, 1)
  assert.deepEqual(commands[0], {
    kind: 'answerQuestion',
    commandId: 'command-1',
    sessionId: 'session-1',
    requestId: 'request-1',
    answers
  })
  resolve(receipt(commands[0]))
  assert.deepEqual(await duplicate, await first)
  assert.deepEqual(source.read().questions[0], initial, 'admission must not claim delivery or resolution')
  source.event(changed(6, request({ question: { questions, answers } })))
  assert.equal(source.read().questions[0].submitting, true)
  assert.deepEqual(source.read().questions[0].answers, answers)
  source.event(changed(7, request({ responseSubmitted: true, question: { questions, answers } })))
  assert.equal(source.read().questions[0].status, 'pending')
  assert.equal(source.read().questions[0].submitting, true)
  source.event(changed(8, request({ status: 'expired', uncertain: true, question: { questions, answers } })))
  assert.equal(source.read().questions[0].status, 'expired')
  assert.equal(source.read().questions[0].submitting, false)
  assert.equal(source.read().questions[0].uncertain, true)
  assert.deepEqual(source.read().questions[0].answers, answers)
  source.close()
})

test('sequence-stamped detail reads cannot overwrite newer updates or resurrect removed Sessions', () => {
  const source = createRealConversationSource(async () => {
    throw new Error('Unexpected command')
  })
  source.detail(detail(10, [request()]))
  source.event(changed(12, request({ status: 'resolved', question: { questions, answers } })))
  source.detail(detail(11, [request()]))
  assert.equal(source.read().questions[0].status, 'resolved')
  source.event(changed(11, request()))
  assert.equal(source.read().questions[0].status, 'resolved')
  source.event(changed(13, request({ question: null })))
  source.detail(detail(12, [request()]))
  assert.deepEqual(source.read().questions, [])
  source.updateSnapshot({ sequence: 14, sessions: [] })
  assert.deepEqual(source.read().questions, [])
  source.close()
})

test('a snapshot older than a Request event cannot remove that Session from the projection', () => {
  const source = createRealConversationSource(async () => {
    throw new Error('Unexpected command')
  })
  source.event(changed(32, request()))
  source.updateSnapshot({ sequence: 31, sessions: [] })
  assert.equal(source.read().questions[0].id, 'request-1')
  source.updateSnapshot({ sequence: 33, sessions: [] })
  assert.deepEqual(source.read().questions, [])
  source.close()
})
