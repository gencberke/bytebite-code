import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { clearRemoteStorage } from '../src/remote-source/grant-storage'
import { SessionController } from '../src/app/session-controller'
import type {
  ApprovalRequest,
  EngineEvent,
  RemoteAgentCall,
  SessionSummary,
  TurnOverview
} from '../src/generated/contracts'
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
    queue: undefined as SessionSummary['queue'] | undefined,
    editable: undefined as string[] | undefined,
    updates: undefined as EngineEvent[] | undefined,
    unread: true,
    present: true,
    viewMissing: false,
    pageShift: false,
    child: false,
    fork: false,
    createdFork: false,
    branchTurn: undefined as TurnOverview | undefined,
    bound: false,
    projectId: null as string | null,
    before: undefined as ((call: RemoteAgentCall) => Promise<void>) | undefined,
    loseReply: false,
    missed: false,
    working: false,
    rejectRead: false,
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
      if (state.before) await state.before(call)
      const stamp = { epoch: 'epoch', sequence }
      const summary: SessionSummary = {
        ...session,
        projectId: state.projectId,
        ...(state.fork ? { remoteFork: { available: true, bound: true } } : {}),
        ...(state.child
          ? { childRequests: [{ sessionId: 'child', itemId: 'delegation', requests: 1, questions: 0 }] }
          : {}),
        unread,
        ...(working ? { latestTurnStatus: 'working', pendingQuestions: 1 } : {})
      }
      const latestTurn: TurnOverview = working ? { ...turn, status: 'working', settledAtMs: null } : turn
      const branch: SessionSummary = {
        ...summary,
        id: 'branch',
        title: 'Branch',
        fork: { sourceId: session.id, sourceReference: '', turnId: turn.id, position: turn.position, boundary: null },
        remoteFork: { bound: state.bound, available: state.bound }
      }
      switch (call.kind) {
        case 'sessionAction':
          if (call.action.kind !== 'fork') throw new Error('Unexpected action')
          state.createdFork = true
          if (state.loseReply) throw new Error('Reply lost')
          return {
            kind: 'sessionAction',
            receipt: {
              commandId: call.intentId,
              accepted: true,
              sessionId: branch.id,
              projectId: null,
              turnId: null,
              error: null
            }
          }
        case 'sessionRows':
          return {
            kind: 'sessionRows',
            ...stamp,
            sessions: state.present
              ? [summary, ...(state.createdFork ? [branch] : [])].filter((row) => call.sessionIds.includes(row.id))
              : []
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
            sessions: state.present ? [summary, ...(state.createdFork ? [branch] : [])] : [],
            nextOffset: null
          }
        case 'models':
          return {
            kind: 'models',
            catalog: {
              sessionId: call.sessionId,
              supportsAttachments: true,
              permission: {
                id: 'ask',
                label: 'Ask',
                level: 'approval-required',
                warning: false,
                description: 'Ask the host.'
              },
              provider: model.provider,
              selection: model,
              models: [
                { id: model.model, label: 'First', efforts: [], isDefault: true },
                { id: 'other', label: 'Second', efforts: ['low', 'high'], defaultEffort: 'low', isDefault: false }
              ],
              revision: 'revision-' + sequence,
              editable: true,
              truncated: false
            }
          }
        case 'sessionChanges':
        case 'sessionView':
          if (!state.present || state.viewMissing) throw new Error('Session unavailable')
          if (state.waitForView) await state.waitForView
          if (state.createdFork && call.sessionId === branch.id)
            return {
              kind: 'sessionView',
              template: null,
              revision: 'branch-1',
              activity: 'branch',
              ...(call.kind === 'sessionChanges' ? { updates: [] } : {}),
              control: {
                ...stamp,
                sessionId: branch.id,
                summary: branch,
                latestTurn: state.branchTurn ?? null,
                runtimePresent: false,
                pendingRequests: []
              }
            }
          if (state.child && call.sessionId === 'child')
            return {
              kind: 'sessionView',
              template: null,
              ...(call.kind === 'sessionChanges' ? { updates: state.updates } : {}),
              revision: 'child-1',
              activity: 'child-activity',
              control: {
                ...stamp,
                sessionId: 'child',
                summary: { ...session, id: 'child', title: 'Review', pendingRequests: 1 },
                latestTurn: { ...latestTurn, sessionId: 'child' },
                runtimePresent: true,
                pendingRequests: [{ ...question, question: null }]
              }
            }
          return {
            kind: 'sessionView',
            ...(call.kind === 'sessionChanges' ? { updates: state.updates, editableQueueIds: state.editable } : {}),
            revision: 'revision-' + sequence,
            activity: 'activity-' + sequence,
            template: { folder: 'Code', provider: model.provider, model: model.model, mode: 'Default' },
            control: {
              ...stamp,
              sessionId: summary.id,
              summary: state.queue ? { ...summary, queue: state.queue } : summary,
              latestTurn,
              runtimePresent: working,
              pendingRequests: working ? [question] : []
            }
          }
        case 'children': {
          const { historyItem } = await import(
            new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
          )
          return {
            kind: 'activity',
            page: {
              ...stamp,
              sessionId: call.sessionId,
              parentId: call.sessionId,
              collectionRevision: null,
              entries: [historyItem(call.sessionId, turn.id, 'child-item', 1, { kind: 'subagent' })],
              beforeCursor: null,
              afterCursor: null,
              hasOlder: false,
              hasNewer: false
            }
          }
        }
        case 'timeline':
          return {
            kind: 'timeline',
            page: {
              ...stamp,
              sessionId: call.sessionId,
              parentId: null,
              collectionRevision: null,
              entries: call.sessionId === branch.id ? [] : [{ ...latestTurn, sessionId: call.sessionId }],
              beforeCursor: null,
              afterCursor: null,
              hasOlder: false,
              hasNewer: false
            }
          }
        case 'messageBlock':
          return { kind: 'messageBlock', received: call.offset + atob(call.dataBase64).length }
        case 'queueAction':
          assert.equal(call.action.kind, 'resume')
          assert.ok(state.queue)
          state.queue = { ...state.queue, paused: true, pauseReason: 'Check the provider settings.' }
          state.sequence++
          return { kind: 'accepted' }
        case 'markRead':
          if (state.rejectRead) throw new Error('Activity changed.')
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
            sessionId: call.kind === 'start' ? 'created' : call.kind === 'send' ? call.sessionId : summary.id,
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

async function connect(t: test.TestContext, stream = false, manage = false) {
  const remote = host()
  if (stream)
    remote.peer = {
      ...remote.peer,
      features: manage ? ['historyUpdates', 'catalog', 'sessionControls'] : ['historyUpdates']
    }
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
  return { ...remote, source, controller, close }
}

async function open(t: test.TestContext, stream = false, manage = false) {
  const remote = await connect(t, stream, manage)
  await remote.controller.select(session.id)
  await until(() => !!remote.controller.read().control && !!remote.controller.read().timeline)
  return remote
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
  state.working = true
  state.unread = true
  state.sequence++
  const historyReads = () => calls.filter((call) => call.kind === 'sessionView').length
  const before = historyReads()
  source.updatePeer({ ...peer, cursor: 'finished elsewhere' })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  assert.equal(historyReads(), before, 'a hidden history does not consume tool updates')
  assert.equal(marks(), read)
  source.show(true)
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.equal(marks(), read + 1)
  assert.equal(historyReads(), before + 1, 'returning catches up once')
})

test('an open view respects a deliberate unread mark from another computer until selected again', async (t) => {
  const { source, controller, peer, state, calls } = await open(t)
  const marks = () => calls.filter((c) => c.kind === 'markRead').length
  const read = marks()
  state.unread = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'explicit unread' })
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.equal(marks(), read)
  assert.equal(controller.sidebar.read().sessions.find((row) => row.id === session.id)?.unread, true)
  await controller.select(session.id)
  await until(() => marks() === read + 1)
})

test('a rejected old read cannot retry against a newer unread reminder for the same turn', async (t) => {
  const { controller, source, peer, state, calls } = await open(t)
  const marks = () => calls.filter((call) => call.kind === 'markRead').length
  const initial = marks()
  state.unread = true
  state.rejectRead = true
  await controller.select(session.id)
  await until(() => marks() > initial)
  // The stale response wins the race with the host's batched change notice.
  await new Promise<void>((resolve) => setImmediate(resolve))
  state.rejectRead = false
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'manual reminder' })
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.equal(marks(), initial + 1)
  assert.equal(state.unread, true)
})

test('a hidden split does not acknowledge a Session while another pane of the same computer is visible', async (t) => {
  const { controller, source, state, calls } = await open(t)
  await controller.select()
  const split = source.createPane()
  const other = new SessionController(split, platform)
  t.after(() => other.close())
  await until(() => !!other.read().snapshot && !other.read().selectionPending)
  state.unread = true
  state.sequence++
  const marks = () => calls.filter((call) => call.kind === 'markRead').length
  const initial = marks()
  split.show(false)
  source.show(true)
  await other.select(session.id)
  await until(() => !!other.read().control)
  assert.equal(marks(), initial)
  split.show(true)
  await until(() => marks() === initial + 1)
})

test('Resume observes a new pause even when the host coalesces both transitions', async (t) => {
  const { source, controller, state, peer } = await open(t, true)
  const entry = { id: 'queued', text: 'pending', modelSelection: model, runtimeMode: 'default', workModes: null }
  state.queue = { entries: [entry], paused: true, pauseReason: null }
  state.editable = [entry.id]
  state.sequence++
  source.updatePeer({ ...peer, features: ['historyUpdates', 'sessionControls'], cursor: 'paused' })
  await until(() => controller.read().control?.sequence === state.sequence)
  const work = source.workControl!
  const displayed = () => work.read().sessions[session.id]!
  const before = displayed().unpaused ?? 0
  assert.ok((await work.resume(session.id, 'resume-1')).accepted)
  await until(() => displayed()?.pausedReason === 'Check the provider settings.')
  assert.ok(displayed().paused)
  assert.equal(displayed().unpaused, before + 1)
})

test('a sidebar summary or truncated queue never turns an unfinished edit into a second send', async (t) => {
  const { controller, source, peer, state, calls } = await open(t, true)
  const entry = { id: 'queued', text: 'original', modelSelection: model, runtimeMode: 'default', workModes: null }
  state.queue = { entries: [entry], paused: true, pauseReason: null }
  state.editable = [entry.id]
  state.sequence++
  source.updatePeer({ ...peer, features: ['historyUpdates', 'sessionControls'], cursor: 'queue' })
  await until(() => controller.read().control?.sequence === state.sequence)
  controller.setDraft('Independent draft')
  controller.composer.beginEdit(session.id, entry)
  controller.composer.setEditText('Unfinished edit')
  await controller.select()
  state.sequence++
  state.queue = { entries: [], paused: true, pauseReason: null }
  state.editable = undefined
  source.updatePeer({ ...peer, cursor: 'summary' })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  await controller.select(session.id)
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.equal(controller.composer.editing()?.text, 'Unfinished edit')
  controller.composer.cancelEdit({ kind: 'session', id: session.id })
  assert.equal(controller.composer.readDraft(), 'Independent draft')
  assert.equal(calls.filter((call) => call.kind === 'send').length, 0)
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

test('a host without a usable launch template explains recovery and preserves the unsent draft', async (t) => {
  const { source, controller, peer, calls } = await connect(t, true, true)
  controller.setDraft('Keep this first message')
  let blocked: 'catalog' | 'selection' | 'permissions' | undefined = 'catalog'
  source.updatePeer({
    ...peer,
    async agent(call) {
      const reply = await peer.agent(call)
      if (reply.kind === 'sessionView' && blocked) reply.template = null
      if (reply.kind === 'models') {
        if (blocked === 'catalog') {
          reply.catalog.editable = false
          reply.catalog.models = []
          reply.catalog.reason = 'private host diagnostic'
        }
        if (blocked === 'selection') reply.catalog.models = reply.catalog.models.slice(1)
      }
      return reply
    }
  })
  for (const [reason, guidance] of [
    ['catalog', /Settings → Providers.*Host/],
    ['selection', /model.*Host/],
    ['permissions', /another session.*Host/]
  ] as const) {
    blocked = reason
    await controller.prepareRemoteDraft({ id: session.id })
    const error = controller.selectedSession.read().error ?? ''
    assert.match(error, guidance)
    assert.doesNotMatch(error, /private host diagnostic/)
    assert.equal(controller.read().snapshot?.draft, null)
    assert.equal(controller.composer.readDraft(), 'Keep this first message')
  }
  assert.ok(!calls.some((c) => c.kind === 'start' || c.kind === 'setModel'))
  blocked = undefined
  await controller.prepareRemoteDraft({ id: session.id })
  assert.equal(controller.selectedSession.read().error, undefined)
  await controller.send()
  assert.deepEqual(
    calls.filter((c) => c.kind === 'start').map((c) => c.text),
    ['Keep this first message']
  )
})

test('changing the first model in a host project keeps the reviewed draft sendable with its files', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true, true)
  state.projectId = 'remote-workbench'
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'project' })
  await until(() => controller.read().snapshot?.sessions[0]?.projectId === state.projectId)
  await source.prepareStart(session.id)
  controller.setDraft('A first prompt in this project')
  await controller.configure('other', 'high')
  controller.composer.files('drop', [new File(['Note'], 'phone-note.txt')])
  assert.equal(controller.block, undefined)
  await controller.send()
  const first = calls.find((c) => c.kind === 'start')
  assert.equal(first?.selection?.model, 'other')
  assert.equal(first?.files?.[0]?.name, 'phone-note.txt')
  assert.equal(first?.text, 'A first prompt in this project')
})

test('a remote draft switches harness and model without changing the source or losing the text', async (t) => {
  const { source, controller, peer, calls } = await open(t)
  await controller.select()
  source.updatePeer({
    ...peer,
    features: ['catalog', 'sessionControls', 'launchProviders'],
    async agent(call) {
      if (call.kind !== 'launchProviders') return peer.agent(call)
      const reply = await peer.agent({ kind: 'models', sessionId: call.sessionId })
      assert.ok(reply.kind === 'models')
      const { catalog } = reply
      return {
        kind: 'launchProviders',
        revision: catalog.revision,
        providers: [
          { name: 'Original', provider: model.provider, current: true, catalog },
          {
            name: 'Work',
            provider: 'Claude',
            current: false,
            catalog: {
              ...catalog,
              provider: 'Claude',
              revision: 'work-profile',
              selection: { ...model, provider: 'Claude' }
            }
          },
          { name: 'OpenCode', provider: 'OpenCode', current: false, catalog: null }
        ]
      }
    }
  })
  await source.prepareStart(session.id)
  controller.setDraft('Keep my text')
  const rail = controller.read().workControl?.draftModels?.harness
  assert.ok(rail)
  assert.ok(rail.instances[2]?.unavailableReason)
  rail.onChange('work-profile')
  assert.equal(controller.read().snapshot?.draft?.provider, 'Claude')
  assert.equal(controller.read().snapshot?.sessions[0]?.provider, model.provider)
  assert.equal(controller.composer.readDraft(), 'Keep my text')
  await controller.configure('other', 'high')
  await controller.send()
  const first = calls.find((c) => c.kind === 'start')
  assert.equal(first?.harnessRevision, 'work-profile')
  assert.deepEqual(first?.selection, { provider: 'Claude', model: 'other', effort: 'high' })
  assert.equal(first?.text, 'Keep my text')
})

test('changing a launch model belongs to the draft and survives review without changing the source', async (t) => {
  const { source, controller, calls, peer, state } = await open(t)
  await controller.select()
  const authorized = { ...peer, features: ['catalog', 'sessionControls'] }
  source.updatePeer(authorized)
  await source.prepareStart(session.id)
  const before = controller.read().snapshot?.draft?.workModeRevision
  await controller.configure('other', 'high')
  const choice = { provider: model.provider, model: 'other', effort: 'high' }
  assert.deepEqual(controller.read().snapshot?.draft?.selection, choice)
  assert.notEqual(controller.read().snapshot?.draft?.workModeRevision, before)
  assert.equal(
    calls.some((call) => call.kind === 'setModel'),
    false
  )
  await source.prepareStart(session.id)
  assert.deepEqual(controller.read().snapshot?.draft?.selection, choice)
  controller.setDraft('Use this model for the new session only')
  state.sequence++
  await controller.send()
  const first = calls.find((c) => c.kind === 'start')
  assert.ok(first && first.revision === 'revision-1')
  assert.deepEqual(first.selection, choice)
  assert.deepEqual(controller.read().snapshot?.draft?.selection, choice)
  assert.equal(controller.composer.readDraft(), 'Use this model for the new session only')
  source.updatePeer({ ...authorized, features: ['catalog'] })
  await controller.send()
  assert.equal(calls.filter((c) => c.kind === 'start').length, 1)
  assert.equal(controller.composer.readDraft(), 'Use this model for the new session only')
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

test('remote Turn updates keep the visible history and draft, while a replay gap replaces it once', async (t) => {
  const { controller, source, state, peer, calls } = await open(t, true)
  const previous = controller.read().timeline!
  controller.setDraft('Unsent on this computer')
  const loading: boolean[] = []
  t.after(controller.subscribe(() => loading.push(!!controller.read().historyRead?.pending)))
  calls.length = 0
  state.working = true
  state.sequence++
  state.updates = [
    {
      sequence: state.sequence,
      update: {
        kind: 'turnChanged',
        sessionId: session.id,
        turn: { ...turn, status: 'working', settledAtMs: null }
      }
    }
  ]
  source.updatePeer({ ...peer, cursor: 'tool', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().timeline?.turns.entry(turn.id)?.status === 'working')
  assert.equal(calls.filter((call) => call.kind === 'timeline').length, 0, 'no history reload on tool activity')
  assert.ok(controller.read().timeline === previous)
  assert.ok(!loading.includes(true))
  assert.equal(controller.composer.readDraft(), 'Unsent on this computer')
  assert.ok(controller.read().conversation?.questions.length)
  state.sequence++
  state.updates = []
  source.updatePeer({ ...peer, cursor: 'control', change: { from: 'tool', sessionIds: [session.id] } })
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.ok(controller.read().timeline === previous)
  assert.deepEqual(
    calls.filter((call) => call.kind === 'sessionChanges').map((call) => call.after),
    [1, 2]
  )
  state.sequence++
  state.working = false
  state.updates = undefined
  source.updatePeer({ ...peer, cursor: 'expired', change: { from: 'control', sessionIds: [session.id] } })
  await until(() => controller.read().timeline?.turns.entry(turn.id)?.status === 'completed')
  assert.equal(calls.filter((call) => call.kind === 'timeline').length, 1)
  assert.equal(controller.composer.readDraft(), 'Unsent on this computer')
})

test('reconnect recovers an interrupted first page without a new host event', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true)
  state.updates = []
  state.before = async (call) => {
    if (call.kind === 'timeline') throw new Error('Interrupted')
  }
  await controller.select(session.id)
  await until(() => !!controller.read().historyRead?.error && !!controller.read().control)
  source.updatePeer({ ...peer, online: false })
  state.before = undefined
  source.updatePeer(peer)
  await until(() => controller.read().timeline?.turns.entry(turn.id)?.status === 'completed')
  assert.equal(calls.filter((c) => c.kind === 'timeline').length, 2)
  assert.equal(controller.read().historyRead, undefined)
})

test('the first replay includes events since a delayed timeline page even when controls arrived newer', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true)
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  state.before = async (call) => {
    if (call.kind === 'timeline') await hold
    if (call.kind === 'sessionChanges' && call.after !== null) {
      state.updates =
        call.after === 1
          ? [
              {
                sequence: 2,
                update: {
                  kind: 'turnChanged',
                  sessionId: session.id,
                  turn: { ...turn, status: 'working', settledAtMs: null }
                }
              }
            ]
          : []
    }
  }
  const original = peer.agent
  // Force the timeline and control to observe opposite sides of a Turn change.
  const newer: RemotePeer = {
    ...peer,
    agent: async (call) => {
      if (call.kind === 'sessionChanges') {
        state.sequence = 2
        state.working = true
      }
      if (call.kind === 'timeline') {
        state.sequence = 1
        state.working = false
      }
      return original(call)
    }
  }
  source.updatePeer(newer)
  await controller.select(session.id)
  await until(() => controller.read().control?.sequence === 2 && calls.some((c) => c.kind === 'timeline'))
  state.sequence = 2
  state.working = true
  source.updatePeer({ ...newer, cursor: 'new', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().snapshot?.sequence === 2)
  await new Promise<void>((resolve) => setImmediate(resolve))
  release()
  await until(() => controller.read().timeline?.turns.entry(turn.id)?.status === 'working')
  assert.deepEqual(
    calls.flatMap((c) => (c.kind === 'sessionChanges' && c.after !== null ? [c.after] : [])),
    [1]
  )
  assert.equal(calls.filter((c) => c.kind === 'timeline').length, 1)
})

test('an interrupted child approval recovers even when only that child changes', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true)
  state.child = true
  state.updates = []
  state.before = async (call) => {
    if (call.kind === 'sessionChanges' && call.sessionId === 'child') throw new Error('Interrupted')
  }
  await controller.select(session.id)
  await until(
    () => !!controller.read().timeline && calls.some((c) => c.kind === 'sessionChanges' && c.sessionId === 'child')
  )
  await new Promise<void>((resolve) => setImmediate(resolve))
  assert.equal(controller.selectedSession.read().childApprovals.length, 0)
  state.before = undefined
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'child-2', change: { from: peer.cursor, sessionIds: ['child'] } })
  await until(() => controller.selectedSession.read().childApprovals[0]?.sessionId === 'child')
  assert.equal(controller.selectedSession.read().childApprovals[0]?.request.id, question.id)
})

test('the same revision after reconnect retries an interrupted catalog and read acknowledgment', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true, true)
  state.updates = []
  state.before = async (call) => {
    if (call.kind === 'models' || call.kind === 'markRead') throw new Error('Interrupted')
  }
  await controller.select(session.id)
  await until(
    () =>
      !!controller.read().timeline && calls.some((c) => c.kind === 'models') && calls.some((c) => c.kind === 'markRead')
  )
  await new Promise<void>((resolve) => setImmediate(resolve))
  assert.equal(state.unread, true)
  source.updatePeer({ ...peer, online: false })
  state.before = undefined
  source.updatePeer(peer)
  await until(() => !state.unread && !!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  for (const kind of ['models', 'markRead']) assert.equal(calls.filter((c) => c.kind === kind).length, 2)
  assert.equal(calls.filter((c) => c.kind === 'timeline').length, 1)
})

test('the new connection does not wait on reads still held by the previous transport', async (t) => {
  const { controller, source, peer, state, calls } = await connect(t, true, true)
  let release!: () => void
  const hold = new Promise<void>((resolve) => {
    release = resolve
  })
  t.after(release)
  state.updates = []
  state.before = async (call) => {
    if (call.kind === 'timeline' || call.kind === 'models' || call.kind === 'markRead') {
      await hold
      throw new Error('Old transport timed out')
    }
  }
  await controller.select(session.id)
  const attempts = (kind: string) => calls.filter((c) => c.kind === kind).length
  await until(
    () => !!controller.read().control && !!attempts('timeline') && !!attempts('models') && !!attempts('markRead')
  )
  source.updatePeer({ ...peer, online: false })
  state.before = undefined
  source.updatePeer(peer)
  await until(
    () =>
      !state.unread &&
      !!controller.read().timeline &&
      !!controller.read().workControl?.sessions[session.id]?.supportsAttachments
  )
  const timeline = controller.read().timeline
  release()
  await new Promise<void>((resolve) => setImmediate(resolve))
  assert.ok(controller.read().timeline === timeline)
  assert.equal(controller.read().historyRead, undefined)
  for (const kind of ['timeline', 'models', 'markRead']) assert.equal(attempts(kind), 2)
})

test('changing management access in place updates the open session and launch controls without reloading history', async (t) => {
  const { controller, source, peer, calls } = await open(t, true, true)
  await until(() => !!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  const timeline = controller.read().timeline
  const catalogOnly = { ...peer, features: ['historyUpdates', 'catalog'] }
  calls.length = 0
  source.updatePeer(catalogOnly)
  assert.match(
    controller.read().workControl?.sessions[session.id]?.modelDisabledReason ?? '',
    /Allow managing sessions/
  )
  assert.ok(!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  source.updatePeer(peer)
  assert.ok(controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  assert.ok(controller.read().timeline === timeline)
  assert.equal(calls.length, 0)
  await controller.select()
  await source.prepareStart(session.id)
  controller.setDraft('Keep this launch')
  source.updatePeer(catalogOnly)
  assert.ok(!controller.read().workControl?.draftModels?.supportsAttachments)
  assert.match(controller.read().workControl?.draftModels?.modelDisabledReason ?? '', /Allow managing sessions/)
  source.updatePeer(peer)
  assert.ok(controller.read().workControl?.draftModels?.supportsAttachments)
  assert.equal(controller.composer.readDraft(), 'Keep this launch')
})

test('a negotiated catalog appears for the open session even with the same cursor', async (t) => {
  const { controller, source, peer, calls } = await open(t, true)
  const timeline = controller.read().timeline
  calls.length = 0
  source.updatePeer({ ...peer, features: ['historyUpdates', 'catalog', 'sessionControls'] })
  await until(() => !!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  assert.deepEqual(
    calls.map((c) => c.kind),
    ['models']
  )
  assert.ok(controller.read().timeline === timeline)
})

test('a short interruption keeps the live conversation, draft and scroll anchor while it catches up', async (t) => {
  const { controller, source, state, peer, calls } = await open(t, true)
  const previous = controller.read().timeline!
  const seen = controller.read().control
  controller.setDraft('Keep this text')
  calls.length = 0
  source.updatePeer({ ...peer, online: false })
  assert.equal(controller.read().control, seen)
  assert.ok(controller.read().timeline === previous)
  assert.equal(controller.composer.readDraft(), 'Keep this text')
  await controller.send()
  assert.ok(!calls.some((call) => call.kind === 'send'))
  state.sequence++
  state.updates = []
  source.updatePeer({ ...peer, awaitingChanges: true })
  assert.equal(calls.length, 0)
  source.updatePeer({ ...peer, cursor: 'connected-again', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.ok(controller.read().timeline === previous)
  assert.deepEqual(
    calls.filter((c) => c.kind === 'sessionChanges').map((c) => c.after),
    [1]
  )
  assert.equal(calls.filter((c) => c.kind === 'timeline' || c.kind === 'overview').length, 0)
  assert.equal(controller.composer.readDraft(), 'Keep this text')
  await new Promise<void>((resolve) => setTimeout(resolve, 0))
  calls.length = 0
  source.updatePeer({ ...peer, online: false, cursor: 'connected-again' })
  source.updatePeer({ ...peer, cursor: 'connected-again' })
  await until(() => calls.some((c) => c.kind === 'sessionChanges'))
  assert.equal(
    calls.some((c) => c.kind === 'timeline' || c.kind === 'overview' || c.kind === 'sessionRows'),
    false
  )
  assert.ok(controller.read().timeline === previous)
})

test('two readers share one outstanding read only at the same history position and connection', async (t) => {
  const { source, peer, state, calls } = await open(t, true)
  const second = source.createPane()
  calls.length = 0
  let release!: () => void
  state.waitForView = new Promise<void>((resolve) => {
    release = resolve
  })
  const reads = [
    source.historyReader.resume!(session.id, 'epoch', 1),
    second.historyReader.resume!(session.id, 'epoch', 1),
    second.historyReader.resume!(session.id, 'epoch', 0)
  ]
  release()
  await Promise.all(reads)
  assert.deepEqual(
    calls.filter((c) => c.kind === 'sessionChanges').map((c) => c.after),
    [1, 0]
  )
  await second.historyReader.resume!(session.id, 'epoch', 1)
  assert.equal(calls.filter((c) => c.kind === 'sessionChanges').length, 3)
  const obsolete = source.historyReader.resume!(session.id, 'epoch', 1)
  source.updatePeer({ ...peer, online: false })
  await assert.rejects(obsolete, /connection changed/)
})

test('a lost file receipt survives undoing a file edit without uploading or queueing twice', async (t) => {
  const { controller, calls, state } = await open(t, true, true)
  await until(() => !!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  assert.equal(controller.read().workControl?.sessions[session.id]?.permission?.label, 'Ask')
  controller.setDraft('File request')
  const original = new File([new Uint8Array(128 * 1024 + 7)], 'selected.txt')
  controller.composer.files('drop', [original])
  state.loseReply = true
  await controller.composer.send('queue')
  const sent = calls.find((c) => c.kind === 'send')
  assert.ok(sent?.queue)
  assert.equal(sent.files?.[0]?.sizeBytes, original.size)
  controller.composer.files('paste', [new File(['more'], 'later.txt')])
  const added = controller.composer.draftAttachments.find((f) => f.name === 'later.txt')
  assert.ok(added)
  await controller.composer.removeAttachment(added.id)
  await controller.composer.send('queue')
  assert.deepEqual(
    calls.filter((c) => c.kind === 'messageBlock').map((c) => c.offset),
    [0, 128 * 1024]
  )
  assert.deepEqual(
    calls.filter((c) => c.kind === 'send' || c.kind === 'receipt'),
    [sent, { kind: 'receipt', intentId: sent.intentId }]
  )
  assert.equal(controller.draftAttachments.length, 0)
})

test('reselecting a file after a reload first resolves the original message without another upload', async (t) => {
  const dom = new JSDOM('', { url: 'https://example.invalid' })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else Reflect.deleteProperty(globalThis, 'window')
    dom.window.close()
  })
  const first = await open(t, true, true)
  await until(() => !!first.controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  first.controller.setDraft('Use the attachment')
  const file = new File(['contents'], 'selected.txt')
  first.controller.composer.files('drop', [file])
  first.state.loseReply = true
  await first.controller.send()
  const sent = first.calls.find((c) => c.kind === 'send')
  assert.ok(sent)
  first.close()
  const { controller, calls } = await open(t, true, true)
  await until(() => !!controller.read().workControl?.sessions[session.id]?.supportsAttachments)
  controller.composer.files('drop', [file])
  await controller.send()
  assert.deepEqual(
    calls.filter((c) => c.kind === 'messageBlock' || c.kind === 'send' || c.kind === 'receipt'),
    [{ kind: 'receipt', intentId: sent.intentId }]
  )
  assert.equal(controller.composer.readDraft(), 'Use the attachment')
  assert.equal(controller.draftAttachments.length, 1)
  assert.match(controller.composerStatus.error ?? '', /already delivered/)
})

test('a mounted delegated history follows consecutive child updates from the first timeline without a reload', async (t) => {
  const { controller, source, state, peer, calls } = await open(t, true)
  state.child = true
  const histories = controller.childHistories
  const detail = histories.acquire('child')!
  histories.mount('child', detail)
  t.after(() => histories.unmount('child', detail))
  // The Subagents detail mounts the turns collection without selecting the child.
  await detail.turns.request({ kind: 'latest' })
  let from = peer.cursor
  for (const status of ['working', 'completed'] as const) {
    state.working = status === 'working'
    state.sequence++
    state.updates = [
      {
        sequence: state.sequence,
        update: {
          kind: 'turnChanged',
          sessionId: 'child',
          turn: { ...turn, sessionId: 'child', status, settledAtMs: state.working ? null : 3 }
        }
      }
    ]
    const cursor = 'child-' + state.sequence
    source.updatePeer({ ...peer, cursor, change: { from, sessionIds: ['child'] } })
    await until(() => histories.acquire('child') !== detail || detail.turns.entry(turn.id)?.status === status)
    assert.ok(histories.acquire('child') === detail, 'a live child keeps its mounted timeline')
    assert.equal(detail.turns.entry(turn.id)?.status, status)
    from = cursor
  }
  assert.equal(calls.filter((c) => c.kind === 'timeline' && c.sessionId === 'child').length, 1)
  assert.deepEqual(
    calls
      .filter((c) => c.kind === 'sessionChanges' && c.sessionId === 'child')
      .map((c) => c.kind === 'sessionChanges' && c.after),
    [1, 2]
  )
})

test('an interrupted first subagent list read recovers at the same cursor without reopening history', async (t) => {
  const { controller, source, state, peer, calls } = await open(t, true)
  const dom = new JSDOM('<div id="list"></div>')
  const { window } = dom
  const saved = ['window', 'document'].map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
  Object.assign(globalThis, { window, document: window.document })
  const { createRoot } = await import('react-dom/client')
  const { createElement } = await import('react')
  const { useSubagentList } = await import('../src/screens/use-session-subagents')
  const root = createRoot(window.document.getElementById('list')!)
  t.after(async () => {
    root.unmount()
    await new Promise((resolve) => setTimeout(resolve, 0))
    for (const [key, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else Reflect.deleteProperty(globalThis, key)
    }
    window.close()
  })
  const history = controller.read().timeline!
  function List() {
    const { list, error, reading } = useSubagentList(history)
    return (
      error ??
      (reading
        ? 'Loading'
        : list
            .entries()
            .map((item) => item.id)
            .join(' '))
    )
  }
  state.updates = []
  state.before = async (call) => {
    if (call.kind === 'children') return new Promise<void>(() => {})
  }
  root.render(createElement(List))
  await until(() => calls.some((call) => call.kind === 'children'))
  source.updatePeer({ ...peer, online: false })
  state.before = undefined
  source.updatePeer(peer)
  await until(() => window.document.body.textContent === 'child-item')
  assert.ok(controller.read().timeline === history)
  assert.equal(calls.filter((call) => call.kind === 'children').length, 2)
})

test('a remote fork takes the displayed revision, opens its own session and leaves the source draft intact', async (t) => {
  const { controller, state, calls, peer, source } = await connect(t, true, true)
  state.fork = true
  state.updates = []
  await controller.select(session.id)
  await until(() => !!controller.read().control && !!controller.read().timeline)
  const current = controller.read().control!.summary
  assert.equal(current.providerConversationReference, null)
  assert.equal(controller.canFork(current), true)
  assert.equal(controller.canFork(current, { ...turn, id: 'old' }), false)
  assert.equal(controller.canFork(current, { ...turn, id: 'old', hasNativeBoundary: true }), true)
  controller.setDraft('Continue here later')
  await controller.createFork(session.id, turn.id)
  await until(() => controller.read().control?.summary.id === 'branch')
  const forks = calls.filter((call) => call.kind === 'sessionAction')
  assert.equal(forks.length, 1)
  assert.deepEqual(forks[0]?.action, { kind: 'fork', revision: 'revision-1', turnId: turn.id })
  assert.equal(controller.read().control?.summary.fork?.sourceId, session.id)
  assert.equal(controller.composer.readDraft(), undefined)
  await controller.select(session.id)
  await until(() => controller.read().control?.summary.id === session.id)
  assert.equal(controller.composer.readDraft(), 'Continue here later')
  source.updatePeer({ ...peer, features: ['historyUpdates', 'catalog'] })
  assert.equal(controller.canFork(controller.read().control?.summary), false)
})

test('a fork whose receipt was lost keeps its intent when retried from the menu after reopening at a newer revision', async (t) => {
  const dom = new JSDOM('', { url: 'https://example.invalid' })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else Reflect.deleteProperty(globalThis, 'window')
    dom.window.close()
  })
  const first = await connect(t, true, true)
  first.state.fork = true
  await first.controller.select(session.id)
  await until(() => !!first.controller.read().control)
  first.state.loseReply = true
  await first.controller.createFork(session.id, turn.id)
  assert.ok(first.state.createdFork)
  first.close()
  first.state.sequence++
  first.state.loseReply = false
  const second = createRemoteSessionSource(first.peer)
  const reader = new SessionController(second, platform)
  t.after(() => {
    reader.close()
    second.close()
  })
  await until(() => !!reader.read().snapshot && !reader.read().selectionPending)
  await reader.select(session.id)
  await until(() => !!reader.read().control)
  // The Session menu requests the latest response implicitly. It is the
  // same point the inline fork button requested before the reply was lost.
  await reader.createFork(session.id)
  await until(() => reader.read().selected === 'branch')
  const attempts = first.calls.filter((call) => call.kind === 'sessionAction')
  assert.equal(attempts.length, 2)
  assert.deepEqual(attempts[1], attempts[0])
})

for (const destination of ['another session', 'settings', 'extensions']) {
  test(`a delayed fork on another computer cannot steal focus from ${destination}`, async (t) => {
    const { SessionWorkspace } = await import('../src/screens/session-workspace')
    const active = await open(t, true, true)
    const other = await connect(t, true, true)
    other.state.fork = true
    const workspace = new SessionWorkspace(active.controller)
    const close = workspace.connect()
    const remove = workspace.register('other', other.controller)
    t.after(() => {
      remove()
      close()
    })
    let opened = false
    let release!: () => void
    const hold = new Promise<void>((resolve) => {
      release = resolve
    })
    other.state.before = async (call) => {
      if (call.kind === 'sessionAction') await hold
    }
    const result = other.controller.createFork(session.id, turn.id, {
      open: () => {
        opened = true
      }
    })
    await until(() => other.calls.some((call) => call.kind === 'sessionAction'))
    if (destination === 'settings') workspace.openSettings()
    else if (destination === 'extensions') workspace.openExtensions()
    else await active.controller.select()
    release()
    await result
    assert.ok(other.state.createdFork)
    assert.equal(opened, false)
  })
}

for (const delay of ['sidebar', 'previous control']) {
  test(`fork admission is confirmed even with a late ${delay} read`, async (t) => {
    const { controller, state, calls, source } = await connect(t, true, true)
    state.fork = true
    state.updates = []
    await controller.select(session.id)
    await until(() => !!controller.read().control)
    let release!: () => void
    const held = new Promise<void>((resolve) => {
      release = resolve
    })
    t.after(() => release())
    state.before = async (call) => {
      if ((delay === 'sidebar' || state.bound) && (call.kind === 'sessionRows' || call.kind === 'overview')) await held
      if (call.kind === 'send') {
        state.sequence++
        state.bound = true
      }
    }
    await controller.createFork(session.id, turn.id)
    await until(() => controller.read().control?.summary.id === 'branch' && !!controller.read().timeline)
    const listed = () => !!controller.read().snapshot?.sessions.some((row) => row.id === 'branch')
    let previous: Promise<unknown> | undefined
    if (delay === 'sidebar') assert.equal(listed(), false)
    else {
      await until(listed)
      state.waitForView = held
      const stale = source.historyReader.control('branch')
      previous = stale.then((value) => assert.equal(value.summary.remoteFork?.bound, false))
      await new Promise((resolve) => setImmediate(resolve))
      state.waitForView = undefined
    }
    controller.setDraft('This first message already reached the host')
    const sending = controller.send()
    await until(() => calls.some((call) => call.kind === 'send'))
    // The pre-send read returns after the host accepted this message.
    await new Promise((resolve) => setImmediate(resolve))
    release()
    await previous
    await sending
    assert.equal(controller.composerStatus.error, undefined)
    assert.ok(!controller.composer.readDraft())
    assert.equal(calls.filter((call) => call.kind === 'send').length, 1)
  })
}

test('a partial update for another session cannot clear the first fork message before binding', async (t) => {
  const { controller, state, calls, peer, source } = await connect(t, true, true)
  state.fork = true
  state.updates = []
  await controller.select(session.id)
  await until(() => !!controller.read().control)
  await controller.createFork(session.id, turn.id)
  await until(
    () =>
      controller.read().control?.summary.id === 'branch' &&
      !!controller.read().snapshot?.sessions.some((row) => row.id === 'branch')
  )
  const { historyItem } = await import(
    new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
  )
  state.branchTurn = {
    ...turn,
    id: 'next',
    sessionId: 'branch',
    status: 'working',
    settledAtMs: null,
    userMessage: historyItem('branch', 'next', 'sent-once', 0, { kind: 'userMessage' })
  }
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'other', change: { from: peer.cursor, sessionIds: [session.id] } })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  controller.setDraft('Bind this branch once')
  let finished = false
  const sending = controller.send().finally(() => {
    finished = true
  })
  await until(() => calls.some((call) => call.kind === 'send' && call.sessionId === 'branch'))
  await new Promise((resolve) => setTimeout(resolve, 25))
  assert.equal(finished, false, 'another row cannot confirm an unbound failure')
  state.sequence++
  state.bound = true
  source.updatePeer({ ...peer, cursor: 'bound', change: { from: 'other', sessionIds: ['branch'] } })
  await until(() => finished)
  await sending
  assert.ok(!controller.composer.readDraft())
  assert.equal(calls.filter((call) => call.kind === 'send').length, 1)
})

test('returning to a hidden session acknowledges a manual unread mark at the same turn', async (t) => {
  const { source, controller, state, peer, calls } = await open(t, true)
  await until(() => !state.unread)
  state.updates = []
  calls.length = 0
  source.show(false)
  state.unread = true
  state.sequence++
  source.updatePeer({ ...peer, cursor: 'marked unread elsewhere' })
  await until(() => controller.read().snapshot?.sequence === state.sequence)
  assert.ok(controller.sidebar.read().sessions.find((row) => row.id === session.id)?.unread)
  assert.ok(!calls.some((call) => call.kind === 'markRead' || call.kind === 'sessionChanges'))

  source.show(true)
  await until(() => controller.read().control?.sequence === state.sequence)
  assert.deepEqual(
    calls.filter((call) => call.kind === 'markRead'),
    [{ kind: 'markRead', sessionId: session.id, activity: 'activity-' + state.sequence }]
  )
  assert.equal(state.unread, false)
  assert.ok(!calls.some((call) => call.kind === 'timeline'))
  source.show(false)
  source.show(true)
  assert.equal(calls.filter((call) => call.kind === 'markRead').length, 1)
})

test('an offline session disables its controls until the new connection confirms access', async (t) => {
  const { controller, source, state, peer, calls } = await connect(t, true, true)
  state.fork = true
  state.updates = []
  await controller.select(session.id)
  const work = () => controller.read().workControl?.sessions[session.id]
  const canFork = () => controller.canFork(controller.read().control?.summary)
  await until(() => !!controller.read().timeline && !!work()?.supportsAttachments)
  assert.ok(canFork())
  controller.setDraft('Keep this draft through reconnect')
  const timeline = controller.read().timeline
  calls.length = 0
  source.updatePeer({ ...peer, online: false, features: undefined })
  assert.match(work()?.modelDisabledReason ?? '', /reconnect/)
  assert.ok(!work()?.supportsAttachments && !canFork())
  source.updatePeer({ ...peer, awaitingChanges: true })
  assert.match(work()?.modelDisabledReason ?? '', /reconnect/)
  assert.ok(!work()?.supportsAttachments && !canFork())
  assert.equal(calls.length, 0)
  let release!: () => void
  state.waitForView = new Promise<void>((resolve) => {
    release = resolve
  })
  source.updatePeer(peer)
  await until(() => calls.some((call) => call.kind === 'sessionChanges'))
  assert.match(work()?.modelDisabledReason ?? '', /reconnect/)
  assert.ok(!work()?.supportsAttachments && !canFork())
  await controller.createFork(session.id, turn.id)
  await controller.configureWork({ selection: { ...model, model: 'other', effort: 'low' } })
  assert.ok(!calls.some((call) => call.kind === 'sessionAction' || call.kind === 'setModel'))

  source.updatePeer({ ...peer, features: ['historyUpdates', 'catalog'] })
  release()
  await until(() => !!source.canOperate?.())
  assert.match(work()?.modelDisabledReason ?? '', /Allow managing sessions/)
  assert.ok(!work()?.supportsAttachments && !canFork())
  source.updatePeer(peer)
  assert.equal(work()?.modelDisabledReason, undefined)
  assert.ok(work()?.supportsAttachments && canFork())
  assert.ok(controller.read().timeline === timeline)
  assert.equal(controller.composer.readDraft(), 'Keep this draft through reconnect')
  assert.ok(!calls.some((call) => call.kind === 'timeline'))
})
