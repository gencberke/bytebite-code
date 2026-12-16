import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createRealConversationSource } from '../../apps/desktop/src/real-source/conversation-source.ts'
import { SessionControlState } from '../../apps/desktop/src/app/session-control-state.ts'
import { HistoryReadPool } from '../../apps/desktop/src/app/history-cache-budget.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { ApprovalRequest, CommandReceipt, EngineEvent, SessionControl, TurnProgress } from '../../apps/desktop/src/generated/contracts.ts' */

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
/** @type {(patch?: Partial<ApprovalRequest>) => ApprovalRequest} */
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
/** @type {(sequence: number, pendingRequests?: ApprovalRequest[], sessionId?: string) => SessionControl} */
const control = (sequence, pendingRequests = [request()], sessionId = 'session-1') =>
  partialWire({
    epoch: 'epoch-1',
    sequence,
    sessionId,
    summary: { id: sessionId },
    latestTurn: { id: 'turn-1', sessionId, position: 0 },
    runtimePresent: true,
    pendingRequests
  })
/** @type {(sequence: number, current: ApprovalRequest | null, sessionId?: string) => EngineEvent} */
const changed = (sequence, current, sessionId = 'session-1') =>
  partialWire({
    sequence,
    update: { kind: 'requestChanged', sessionId, request: current, history: { id: 'request-1' } }
  })
/** @type {(command: { commandId: string; sessionId?: string }, accepted?: boolean) => CommandReceipt} */
const receipt = (command, accepted = true) => ({
  commandId: command.commandId,
  sessionId: command.sessionId,
  turnId: 'turn-1',
  projectId: null,
  accepted,
  error: accepted ? null : 'Answer rejected'
})
const deferred = () => {
  let resolve, reject
  const promise = new Promise((yes, no) => {
    resolve = yes
    reject = no
  })
  return { promise, resolve, reject }
}

test('reported progress belongs to the latest Turn of the selected control', () => {
  const source = createRealConversationSource(async () => {
    throw new Error('Unexpected command')
  })
  const current = control(1, [])
  /** @type {TurnProgress} */
  const first = {
    tasks: { explanation: null, steps: [{ id: 't1', text: 'Read files', status: 'inProgress' }] },
    usage: null,
    context: { usedTokens: 45, maxTokens: null }
  }
  source.control({ ...current, latestTurn: { ...current.latestTurn, progress: first } })
  assert.deepEqual(source.read().progress, { 'turn-1': first })
  const second = { ...first, tasks: { explanation: null, steps: [] } }
  source.control({ ...current, sequence: 2, latestTurn: { ...current.latestTurn, progress: second } })
  assert.deepEqual(source.read().progress, { 'turn-1': second })
  source.control({ ...current, sequence: 3, latestTurn: { ...current.latestTurn, id: 'turn-2' } })
  assert.deepEqual(source.read().progress, {})
  source.resync()
  assert.deepEqual(source.read().progress, {})
})

test('selected control preserves complete pending payload, partial and canonical empty answers', async () => {
  const source = createRealConversationSource(async () => {
    throw new Error('Unexpected command')
  })
  source.control(control(5, [request(), request({ id: 'approval', question: null })]))
  assert.deepEqual(source.read().questions, [
    {
      id: 'request-1',
      sessionId: 'session-1',
      turnId: 'turn-1',
      questions,
      answers: [],
      status: 'pending',
      submitting: false,
      uncertain: false,
      canCancel: false
    }
  ])
  assert.deepEqual(source.read().progress, {})
  source.control(control(6, [request({ question: { questions, answers } })]))
  assert.equal(source.read().questions[0].submitting, true)
  assert.deepEqual(source.read().questions[0].answers, answers)
  source.control(control(7, [request({ question: { questions, answers: [] } })]))
  assert.equal(source.read().questions[0].submitting, true)
  assert.deepEqual(source.read().questions[0].answers, [])
  source.control(control(8, [request({ responseSubmitted: true })]))
  assert.equal(source.read().questions[0].submitting, true)
  source.control(control(9, [request({ uncertain: true })]))
  assert.equal(source.read().questions[0].uncertain, true)
  assert.equal((await source.answer('request-1', answers, 'uncertain')).accepted, false)
  source.control(control(10, [request({ status: 'expired', uncertain: true })]))
  assert.deepEqual(source.read().questions, [])
  assert.equal((await source.answer('request-1', answers, 'terminal')).accepted, false)
  source.close()
})

test('answer coalescing clones payload, and a retry after a lost receipt repeats the original command', async () => {
  const calls = [],
    results = []
  const source = createRealConversationSource((command) => {
    calls.push(command)
    const result = deferred()
    results.push(result)
    return result.promise
  })
  source.control(control(5))
  const input = structuredClone(answers)
  const one = source.answer('request-1', input, 'first')
  assert.equal(source.answer('request-1', input, 'first'), one)
  assert.equal((await source.answer('request-1', input, 'competing')).accepted, false)
  input[0].optionIds.push('mutated')
  await Promise.resolve()
  assert.equal(calls.length, 1)
  assert.deepEqual(calls[0].answers, answers)
  results[0].reject(new Error('lost receipt'))
  await assert.rejects(one, /lost receipt/)

  assert.equal(source.read().questions[0].answerReceiptLost, true)
  assert.deepEqual(source.read().questions[0].answers, answers, 'the pending card shows the submitted answer')
  // Editing or submitting from a stale view cannot write a second answer. Only Retry repeats
  // the original command, so the engine can answer from its saved receipt.
  const edited = [{ ...answers[0], text: 'changed meanwhile' }]
  assert.equal((await source.answer('request-1', edited, 'second click')).accepted, false)
  assert.equal(calls.length, 1)
  const retry = source.retryAnswer('request-1')
  assert.equal(source.retryAnswer('request-1'), retry)
  await Promise.resolve()
  assert.equal(calls.length, 2)
  assert.deepEqual(calls[1], calls[0])
  results[1].resolve(receipt(calls[1]))
  assert.equal((await retry).accepted, true)
  assert.equal(calls.length, 2)
  source.close()

  // A retry after switching Sessions and back, once the Request is pending in view again.
  const switched = createRealConversationSource((command) => {
    calls.push(command)
    return calls.length === 3 ? Promise.reject(new Error('IPC failed')) : Promise.resolve(receipt(command))
  })
  switched.control(control(30))
  await assert.rejects(switched.answer('request-1', answers, 'third'), /IPC failed/)
  switched.control(control(31, [], 'session-2'))
  assert.equal((await switched.retryAnswer('request-1')).accepted, false)
  switched.control(control(32))
  assert.equal(switched.read().questions[0].answerReceiptLost, true)
  assert.deepEqual(switched.read().questions[0].answers, answers)
  assert.equal((await switched.retryAnswer('request-1')).accepted, true)
  assert.deepEqual(calls[3], calls[2])
  // Once the engine shows the answer as submitted, a click sends nothing.
  switched.control(control(33, [request({ question: { questions, answers } })]))
  assert.equal((await switched.answer('request-1', answers, 'late')).accepted, false)
  assert.equal(calls.length, 4)
  switched.close()

  let count = 0
  const refused = createRealConversationSource(async (command) => {
    count++
    return receipt(command, false)
  })
  refused.control(control(5))
  assert.equal((await refused.answer('request-1', answers, 'refused')).accepted, false)
  assert.equal((await refused.answer('request-1', answers, 'retry')).accepted, false)
  assert.equal(count, 2)
  refused.close()
})

test('selection and reconnect clear visible actions but keep outstanding submission fences', async () => {
  const pending = deferred(),
    calls = []
  const source = createRealConversationSource((command) => {
    calls.push(command)
    return pending.promise
  })
  source.control(control(20))
  const answer = source.answer('request-1', answers, 'one')
  source.control(undefined)
  assert.deepEqual(source.read().questions, [])
  source.control(control(21, [], 'session-2'))
  source.control(control(22))
  assert.equal((await source.answer('request-1', answers, 'other')).accepted, false)
  source.resync()
  assert.deepEqual(source.read().questions, [])
  source.control(control(23, [request({ question: { questions, answers } })]))
  assert.equal(source.read().questions[0].submitting, true)
  source.control(control(24))
  source.event(changed(19, null))
  assert.equal((await source.answer('request-1', answers, 'other')).accepted, false)
  source.control(undefined)
  source.event(changed(25, null))
  source.control(control(26))
  const replacement = source.answer('request-1', answers, 'other')
  await Promise.resolve()
  assert.equal(calls.length, 2)
  pending.resolve(receipt(calls[0]))
  await answer
  await replacement
  source.close()
})

test('session removal releases fences even when unselected', async () => {
  const source = createRealConversationSource(async (command) => receipt(command))
  source.control(control(3))
  await source.answer('request-1', answers, 'first')
  source.control(undefined)
  source.event({ sequence: 4, update: { kind: 'sessionRemoved', sessionId: 'session-1' } })
  source.control(control(5))
  assert.equal((await source.answer('request-1', answers, 'next')).accepted, true)
  source.close()
})

test('control-state merges delayed reads with newer pending and terminal events', async () => {
  const source = createRealConversationSource(async () => {
    throw new Error('Unexpected command')
  })
  let selected
  selected = new SessionControlState(
    'epoch-1',
    'session-1',
    new HistoryReadPool(),
    () => source.control(selected.read()),
    () => {}
  )
  await selected.refresh(async () => control(10))
  const delayed = deferred()
  const refresh = selected.refresh(() => delayed.promise)
  await Promise.resolve()
  selected.event(12, changed(12, request({ question: { questions, answers } })).update)
  delayed.resolve(control(11))
  await refresh
  assert.deepEqual(source.read().questions[0].answers, answers)
  assert.equal(source.read().questions[0].submitting, true)
  const terminal = deferred()
  const refreshTerminal = selected.refresh(() => terminal.promise)
  await Promise.resolve()
  selected.event(14, changed(14, null).update)
  terminal.resolve(control(13))
  await refreshTerminal
  assert.deepEqual(source.read().questions, [])
  source.resync()
  assert.deepEqual(source.read().questions, [])
  selected.close()
  source.close()
})

test('gap reconciliation clears only older fences when control or snapshot proves closure', async () => {
  let count = 0
  const source = createRealConversationSource(async (command) => {
    count++
    return receipt(command)
  })
  source.control(control(20))
  await source.answer('request-1', answers, 'first')
  source.resync()
  source.snapshot(partialWire({ sequence: 19, sessions: [] }))
  source.control(control(21))
  assert.equal((await source.answer('request-1', answers, 'competing')).accepted, false)
  source.snapshot(partialWire({ sequence: 22, sessions: [{ id: 'session-1', pendingQuestions: 1 }] }))
  assert.equal((await source.answer('request-1', answers, 'competing')).accepted, false)
  source.snapshot(partialWire({ sequence: 23, sessions: [{ id: 'session-1', pendingQuestions: 0 }] }))
  await source.answer('request-1', answers, 'second')
  assert.equal(count, 2)
  // A control older than the second submission cannot erase its fence.
  source.control(control(20, []))
  source.control(control(24))
  assert.equal((await source.answer('request-1', answers, 'competing')).accepted, false)
  source.control(control(25, []))
  source.control(control(26))
  await source.answer('request-1', answers, 'third')
  assert.equal(count, 3)
  source.control(undefined)
  source.snapshot(partialWire({ sequence: 27, sessions: [] }))
  source.control(control(28))
  await source.answer('request-1', answers, 'fourth')
  assert.equal(count, 4)
  source.close()
})
