import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { clearRemoteStorage } from '../src/remote-source/grant-storage'
import { SessionController } from '../src/app/session-controller'
import type { ApprovalRequest, RemoteAgentCall, SessionSummary, TurnOverview } from '../src/generated/contracts'
import type { RemotePeer } from '../src/remote-source/peer'
import { createRemoteSessionSource } from '../src/remote-source/session-source'

const platform = { chooseWorkspace: async () => null }
const model = { provider: 'Provider', model: 'Model', effort: null }
const session: SessionSummary = {
  id: 'existing',
  title: 'Current session',
  workspace: 'Code',
  provider: model.provider,
  providerInstance: model.provider,
  projectId: null,
  providerConversationReference: null,
  pinned: false,
  unread: true,
  createdAtMs: 1,
  lastActivityAtMs: 2,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: model,
  nextWorkModes: null,
  queue: { entries: [], paused: false, pauseReason: null },
  pendingRequests: 0,
  pendingQuestions: 0
}
const text = { preview: 'a', byteLength: '1', complete: true, textRef: { id: 'field', revision: 'v1' } }
const turn: TurnOverview = {
  id: 'last',
  sessionId: session.id,
  origin: 'user',
  position: 0,
  status: 'completed',
  startedAtMs: 1,
  settledAtMs: 2,
  modelProvider: text,
  modelId: text,
  modelEffort: null,
  runtimeMode: text,
  error: null,
  userMessage: null,
  finalAssistantMessage: null,
  itemCount: 0,
  requestCount: 0,
  noticeCount: 0,
  planCount: 0,
  hasUnfinishedContent: false,
  hasUnfinishedMessageContent: false
}
const question: ApprovalRequest = {
  id: 'request',
  turnId: turn.id,
  providerReference: '',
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
  question: {
    questions: [
      { id: 'choice', prompt: 'Which?', options: [], multiSelect: false, allowFreeText: true, optional: false }
    ],
    answers: null
  }
}
function host() {
  const calls: RemoteAgentCall[] = []
  const state = {
    sequence: 1,
    unread: true,
    present: true,
    viewMissing: false,
    pageShift: false,
    loseReply: false,
    missed: false,
    working: false,
    waitForView: undefined as Promise<void> | undefined,
    waitForReply: undefined as Promise<void> | undefined
  }
  const peer: RemotePeer = {
    hostId: 'host',
    accountId: 'account',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: 'initial',
    online: true,
    scopes: ['read', 'operate', 'respond'],
    io: async () => assert.fail('No local or workspace access expected'),
    async agent(call) {
      calls.push(call)
      const { sequence, unread, working } = state
      const stamp = { epoch: 'epoch', sequence }
      const summary: SessionSummary = {
        ...session,
        unread,
        ...(working ? { latestTurnStatus: 'working', pendingQuestions: 1 } : {})
      }
      const latestTurn: TurnOverview = working ? { ...turn, status: 'working', settledAtMs: null } : turn
      switch (call.kind) {
        case 'sessionRows':
          return {
            kind: 'sessionRows',
            ...stamp,
            sessions: state.present && call.sessionIds.includes(summary.id) ? [summary] : []
          }
        case 'overview':
          if (state.pageShift)
            return {
              kind: 'overview',
              ...stamp,
              sequence: sequence + call.offset,
              projects: [],
              // An activity update moved the old second row to the front.
              sessions: [{ ...summary, id: 'other' }],
              nextOffset: call.offset === 0 ? 1 : null
            }
          return {
            kind: 'overview',
            ...stamp,
            projects: [],
            sessions: state.present ? [summary] : [],
            nextOffset: null
          }
        case 'sessionView':
          if (!state.present || state.viewMissing) throw new Error('Session unavailable')
          if (state.waitForView) await state.waitForView
          return {
            kind: 'sessionView',
            revision: 'revision-' + sequence,
            activity: 'activity-' + sequence,
            template: { folder: 'Code', provider: model.provider, model: model.model, mode: 'Default' },
            control: {
              ...stamp,
              sessionId: summary.id,
              summary,
              latestTurn,
              runtimePresent: working,
              pendingRequests: working ? [question] : []
            }
          }
        case 'timeline':
          return {
            kind: 'timeline',
            page: {
              ...stamp,
              sessionId: summary.id,
              parentId: null,
              collectionRevision: null,
              entries: [latestTurn],
              beforeCursor: null,
              afterCursor: null,
              hasOlder: false,
              hasNewer: false
            }
          }
        case 'markRead':
          state.unread = false
          return { kind: 'accepted' }
        case 'answer':
        case 'stop':
          return { kind: 'accepted' }
        case 'closeUnseen':
          return { kind: 'receipt', intentId: call.intentId, status: 'closedUnseen', sessionId: null, turnId: null }
        case 'send':
        case 'receipt':
        case 'start':
          if (state.missed && call.kind === 'receipt')
            return { kind: 'receipt', intentId: call.intentId, status: 'uncertain', sessionId: null, turnId: null }
          if (state.waitForReply) await state.waitForReply
          if (state.loseReply && call.kind !== 'receipt') throw new Error('Connection interrupted')
          if (call.kind === 'start' && call.revision !== 'revision-' + sequence)
            return { kind: 'receipt', intentId: call.intentId, status: 'refused', sessionId: null, turnId: null }
          return {
            kind: 'receipt',
            intentId: call.intentId,
            status: call.kind === 'send' && call.queue ? 'queued' : 'admitted',
            sessionId: call.kind === 'start' ? 'created' : summary.id,
            turnId: 'next'
          }
        default:
          throw new Error('Unexpected call: ' + call.kind)
      }
    }
  }
  return { peer, state, calls }
}

async function until(ready: () => boolean) {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (ready()) return
    await new Promise((resolve) => setTimeout(resolve, 10))
  }
  assert.fail('Timed out waiting for the remote session')
}

async function open(t: test.TestContext) {
  const remote = host()
  const source = createRemoteSessionSource(remote.peer)
  const controller = new SessionController(source, platform)
  let closed = false
  function close() {
    if (closed) return
    closed = true
    controller.close()
    source.close()
  }
  t.after(close)
  await until(() => !!controller.read().snapshot && !controller.read().selectionPending)
  await controller.select(session.id)
  await until(() => !!controller.read().control && !!controller.read().timeline)
  return { ...remote, source, controller, close }
}

test('a live cursor refreshes the selected turn, questions and queue destination', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  assert.deepEqual(
    calls.find((c) => c.kind === 'markRead'),
    { kind: 'markRead', sessionId: session.id, activity: 'activity-1' }
  )
  assert.equal(controller.read().timeline?.turns.entries()[0]?.status, 'completed')
  state.working = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'changed' })
  await until(
    () =>
      controller.read().timeline?.turns.entries()[0]?.status === 'working' &&
      !!controller.read().conversation?.questions.length
  )
  controller.setDraft('Next step')
  await controller.send('queue')
  const queued = calls.find((c) => c.kind === 'send')
  assert.ok(queued?.queue)
  assert.equal(queued.revision, 'revision-2')
  const answers = [{ questionId: 'choice', optionIds: [], text: 'First' }]
  await source.conversation!.answer(question.id, answers, source.commandId())
  assert.deepEqual(
    calls.find((c) => c.kind === 'answer'),
    { kind: 'answer', sessionId: session.id, turnId: turn.id, requestId: question.id, answers }
  )
})

test('a Session of a computer that is not on screen stays unread until it shows', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  const marks = () => calls.filter((c) => c.kind === 'markRead').length
  const read = marks()
  source.show(false)
  state.unread = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'finished elsewhere' })
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.equal(marks(), read)
  source.show(true)
  assert.equal(marks(), read + 1)
})

test('a continuous cursor reads only changed sessions and a skipped cursor reloads the complete list', async (t) => {
  const { controller, calls, source, peer, state } = await open(t)
  calls.length = 0
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'next', change: { from: peer.cursor, sessionIds: ['unrelated'] } })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  assert.deepEqual(
    calls.map((call) => call.kind),
    ['sessionRows']
  )
  calls.length = 0
  state.working = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'another', change: { from: 'next', sessionIds: [session.id] } })
  await until(() => controller.read().timeline?.turns.entries()[0]?.status === 'working')
  assert.equal(
    calls.some((c) => c.kind === 'overview'),
    false
  )
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'gap', change: { from: 'skipped', sessionIds: ['unrelated'] } })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  assert.equal(calls.filter((c) => c.kind === 'overview').length, 1)
})

test('a failing selected session backs off even when the host keeps returning a healthy list', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  t.mock.timers.enable({ apis: ['setTimeout'] })
  calls.length = 0
  state.sequence++
  let failing = true
  source.updatePeer({
    ...peer,
    cursor: 'changed',
    async agent(call) {
      if (failing && call.kind === 'sessionView') throw new Error('History unavailable')
      return peer.agent(call)
    }
  })
  const advance = async (ms: number) => {
    t.mock.timers.tick(ms)
    await new Promise<void>((resolve) => setImmediate(resolve))
    return calls.filter((call) => call.kind === 'overview').length
  }
  assert.equal(await advance(0), 1)
  assert.equal(await advance(1000), 2)
  assert.equal(await advance(1999), 2)
  assert.equal(await advance(1), 3)
  assert.equal(await advance(3999), 3)
  failing = false
  assert.equal(await advance(1), 4)
  assert.equal(controller.read().control?.sequence, state.sequence)
  assert.equal(await advance(30000), 4)
})

test('a remote composer never dispatches if persisting its receipt identity fails', async (t) => {
  const { calls, controller } = await open(t)
  const { ComposerDraftStorage } = await import('../src/app/composer-draft-storage.ts')
  t.mock.method(ComposerDraftStorage.prototype, 'writePending', () => false)
  controller.setDraft('Keep this in the composer')
  await controller.send()
  assert.equal(
    calls.some((c) => c.kind === 'send'),
    false
  )
})

test('undoing edits during and after a lost reply reconciles the original remote receipt', async (t) => {
  const { controller, calls, state } = await open(t)
  state.loseReply = true
  controller.setDraft('Do this once')
  const pending = controller.send()
  const sent = calls.find((call) => call.kind === 'send')
  assert.ok(sent)
  controller.setDraft('Do this once!')
  controller.setDraft('Do this once')
  await pending
  assert.equal(controller.composer.retryPrimaryMode(), 'send')
  controller.setDraft('Different request')
  assert.equal(controller.composer.retryPrimaryMode(), undefined)
  controller.setDraft('Do this once')
  await controller.send()
  assert.deepEqual(
    calls.filter((call) => call.kind === 'send' || call.kind === 'receipt'),
    [sent, { kind: 'receipt', intentId: sent.intentId }]
  )
  controller.setDraft('Another task')
  await controller.send()
  controller.setDraft('Edited task')
  await controller.send()
  const sends = calls.filter((call) => call.kind === 'send')
  assert.deepEqual(
    sends.map((call) => call.text),
    ['Do this once', 'Another task', 'Edited task']
  )
  assert.notEqual(sends[1]!.intentId, sends[2]!.intentId)
})

test('late remote failures cannot restore a cleared grant or overwrite a replacement receipt', async (t) => {
  const dom = new JSDOM('', { url: 'https://example.invalid' })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else Reflect.deleteProperty(globalThis, 'window')
    dom.window.close()
  })
  for (const retry of [false, true]) {
    const first = await open(t)
    first.state.loseReply = true
    first.controller.setDraft('Original')
    if (retry) await first.controller.send()
    let release!: () => void
    first.state.waitForReply = new Promise<void>((resolve) => {
      release = resolve
    })
    const pending = first.controller.send()
    assert.ok(first.calls.some((call) => call.kind === (retry ? 'receipt' : 'send')))
    first.close()
    clearRemoteStorage(first.peer)
    assert.equal(dom.window.localStorage.length, 0)
    if (!retry) {
      release()
      await pending
      assert.equal(dom.window.localStorage.length, 0)
      continue
    }
    const second = await open(t)
    second.state.loseReply = true
    second.controller.setDraft('Replacement')
    await second.controller.send()
    const replacement = second.calls.find((call) => call.kind === 'send')
    assert.ok(replacement)
    second.close()
    release()
    await pending
    const restored = await open(t)
    assert.equal(restored.controller.composer.readDraft(), 'Replacement')
    await restored.controller.send()
    assert.deepEqual(
      restored.calls.filter((call) => call.kind === 'send' || call.kind === 'receipt'),
      [{ kind: 'receipt', intentId: replacement.intentId }]
    )
  }
})

test('preparing a session cannot follow a template moved to another project', async (t) => {
  const { source, controller, peer, calls } = await open(t)
  await controller.select()
  source.updatePeer({
    ...peer,
    async agent(call) {
      const reply = await peer.agent(call)
      if (reply.kind === 'sessionView') reply.control.summary.projectId = 'another-project'
      return reply
    }
  })
  await assert.rejects(source.prepareStart(session.id), /Review the session settings/)
  assert.equal(controller.read().snapshot?.draft, null)
  assert.ok(!calls.some((call) => call.kind === 'start'))
})

test('a refused start refreshes only the reviewed template and waits for a new Send', async (t) => {
  const { source, controller, state, calls } = await open(t)
  await controller.select()
  await source.prepareStart(session.id)
  calls.length = 0
  state.sequence++
  controller.setDraft('New conversation')
  await controller.send()
  const first = calls.find((c) => c.kind === 'start')
  assert.ok(first)
  assert.equal(first.sessionId, session.id)
  assert.equal(first.revision, 'revision-1')
  assert.equal(calls.filter((c) => c.kind === 'start').length, 1)
  assert.deepEqual(
    calls.filter((c) => c.kind === 'sessionView'),
    [{ kind: 'sessionView', sessionId: session.id }]
  )
  assert.equal(controller.composer.readDraft(), 'New conversation')
  assert.equal(controller.read().snapshot?.draft?.workModeRevision, 'revision-2')
  assert.match(controller.composerStatus.error ?? '', /Review the refreshed settings/)
  await controller.send()
  const starts = calls.filter((c) => c.kind === 'start')
  assert.equal(starts.length, 2)
  assert.equal(starts[1]!.revision, 'revision-2')
  assert.equal(starts[1]!.text, 'New conversation')
  assert.notEqual(starts[1]!.intentId, first.intentId)
})

test('a late settings read after refusal cannot replace a newer choice or text', async (t) => {
  const { source, controller, state, calls } = await open(t)
  await controller.select()
  await source.prepareStart(session.id)
  calls.length = 0
  state.sequence++
  let release!: () => void
  state.waitForView = new Promise<void>((resolve) => {
    release = resolve
  })
  controller.setDraft('Original')
  const pending = controller.send()
  await until(() => calls.some((c) => c.kind === 'sessionView'))
  state.waitForView = undefined
  state.sequence++
  await source.prepareStart(session.id)
  controller.setDraft('Edited while checking')
  release()
  await pending
  assert.equal(controller.read().snapshot?.draft?.workModeRevision, 'revision-3')
  assert.equal(controller.composer.readDraft(), 'Edited while checking')
  assert.equal(calls.filter((c) => c.kind === 'start').length, 1)
})

test('a failed template refresh keeps the draft and a definite refusal stays retryable by reselection', async (t) => {
  const { source, controller, state, calls, peer } = await open(t)
  await controller.select()
  await source.prepareStart(session.id)
  state.sequence++
  source.updatePeer({
    ...peer,
    async agent(call) {
      if (call.kind === 'sessionView') throw new Error('private host diagnostic')
      return peer.agent(call)
    }
  })
  controller.setDraft('Keep this draft')
  await controller.send()
  assert.match(controller.composerStatus.error ?? '', /Reselect the source session/)
  assert.doesNotMatch(controller.composerStatus.error ?? '', /private host diagnostic/)
  assert.equal(controller.composer.retryPrimaryMode(), undefined)
  assert.equal(controller.composer.readDraft(), 'Keep this draft')
  assert.equal(controller.read().snapshot?.draft?.workModeRevision, 'revision-1')
  source.updatePeer(peer)
  await source.prepareStart(session.id)
  assert.equal(controller.read().snapshot?.draft?.workModeRevision, 'revision-2')
  assert.equal(controller.composer.readDraft(), 'Keep this draft')
  assert.equal(calls.filter((c) => c.kind === 'start').length, 1)
})

test('an explicit receipt check can retire an undelivered intent without resending the draft', async (t) => {
  const { controller, calls, state } = await open(t)
  state.loseReply = true
  controller.setDraft('Do this once')
  await controller.send()
  const first = calls.find((c) => c.kind === 'send')
  assert.ok(first)
  state.loseReply = false
  state.missed = true
  await controller.send()
  assert.equal(controller.composer.readDraft(), 'Do this once')
  assert.deepEqual(
    calls.filter((c) => ['send', 'receipt', 'closeUnseen'].includes(c.kind)),
    [first, { kind: 'receipt', intentId: first.intentId }, { kind: 'closeUnseen', intentId: first.intentId }]
  )
  assert.equal(controller.composer.retryPrimaryMode(), undefined)
  state.missed = false
  await controller.send()
  const sends = calls.filter((c) => c.kind === 'send')
  assert.equal(sends.length, 2)
  assert.notEqual(sends[1]!.intentId, first.intentId)
})

test('losing a start reply keeps the original intent until receipt lookup', async (t) => {
  const { source, controller, state, calls } = await open(t)
  await controller.select()
  await source.prepareStart(session.id)
  calls.length = 0
  state.loseReply = true
  controller.setDraft('Only once')
  await controller.send()
  const first = calls.find((c) => c.kind === 'start')
  assert.ok(first)
  assert.ok(!calls.some((c) => c.kind === 'sessionView'))
  state.sequence++
  await controller.send()
  assert.deepEqual(
    calls.filter((c) => c.kind === 'start' || c.kind === 'receipt'),
    [first, { kind: 'receipt', intentId: first.intentId }]
  )
})

test('disconnect fences late reads and a read-only grant cannot stop work', async (t) => {
  const { source, peer, calls } = await open(t)
  const pending = source.historyReader.control(session.id)
  source.updatePeer({ ...peer, online: false })
  await assert.rejects(pending, /connection changed/)
  source.updatePeer({ ...peer, scopes: ['read'] })
  const receipt = await source.submit({
    kind: 'interrupt',
    commandId: source.commandId(),
    sessionId: session.id,
    turnId: turn.id
  })
  assert.equal(receipt.accepted, false)
  assert.equal(
    calls.some((c) => c.kind === 'stop'),
    false
  )
})

test('a moving overview page cannot erase the selected session or its pending draft', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  controller.setDraft('My unsent message')
  calls.length = 0
  state.pageShift = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'full-refresh' })
  await until(() => controller.read().snapshot?.sessions.some((row) => row.id === 'other') === true)
  assert.equal(controller.read().selected, session.id)
  assert.equal(controller.composer.readDraft(), 'My unsent message')
  assert.deepEqual(
    calls.filter((c) => c.kind === 'sessionRows'),
    [{ kind: 'sessionRows', sessionIds: [session.id] }]
  )
})

test('deleting the selected remote session clears it and its draft without a refresh error loop', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  const target = { kind: 'session' as const, id: session.id }
  controller.setDraft('Draft kept for a deleted session')
  assert.equal(controller.composer.readDraft(target), 'Draft kept for a deleted session')
  calls.length = 0
  state.present = false
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'deleted', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().selected === undefined)
  await new Promise((resolve) => setTimeout(resolve, 20))
  assert.equal(controller.read().selected, undefined)
  assert.equal(controller.read().error, undefined)
  assert.equal(controller.composer.readDraft(target), undefined)
  assert.equal(
    controller.read().snapshot?.sessions.some((row) => row.id === session.id),
    false
  )
  assert.equal(
    calls.some((call) => call.kind === 'overview'),
    false
  )
})

test('a session deleted between snapshot and control refresh clears without reporting a refresh loop', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  const target = { kind: 'session' as const, id: session.id }
  controller.setDraft('Removed during refresh')
  calls.length = 0
  state.viewMissing = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'missing-view', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().selected === undefined)
  await new Promise((resolve) => setTimeout(resolve, 20))
  assert.equal(controller.read().selected, undefined)
  assert.equal(controller.read().error, undefined)
  assert.equal(controller.composer.readDraft(target), undefined)
  assert.equal(
    calls.some((call) => call.kind === 'sessionView'),
    true
  )
  assert.equal(
    calls.some((call) => call.kind === 'overview'),
    false
  )
})

test('a remote retry requires confirmation that the original input is complete as text', async (t) => {
  const { controller, calls } = await open(t)
  const failed: TurnOverview = {
    ...turn,
    status: 'failed',
    userMessage: {
      id: 'm',
      sessionId: session.id,
      turnId: turn.id,
      position: 1,
      kind: 'userMessage',
      completed: true,
      createdAtMs: 1,
      text,
      work: null
    }
  }
  assert.equal(controller.canTryAgain(failed), false)
  await controller.tryAgain(failed)
  assert.equal(calls.filter((c) => c.kind === 'send').length, 0)
  assert.equal(controller.canTryAgain({ ...failed, textOnlyRetry: true }), true)
})
