import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionNotifications } from '../../apps/desktop/src/app/session-notifications.ts'
import { RealNotificationSettings } from '../../apps/desktop/src/real-source/notification-settings.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { EngineEvent, SessionSummary, Snapshot, TurnOverview, TurnStatus } from '../../apps/desktop/src/generated/contracts.ts' */
/** @import { NotificationHost, NotificationPreferences, SessionNotification } from '../../apps/desktop/src/app-source/notifications-source.ts' */

/** The engine time of the connection's snapshot: a settled Session's last activity. */
const CONNECTED_AT = 1_000

/** A host that records deliveries and removals and answers as `answer` says. */
/** @param {() => import('../../apps/desktop/src/app-source/notifications-source.ts').NotificationDelivery} answer */
function host(answer = () => 'shown') {
  /** @type {SessionNotification[]} */
  const delivered = []
  /** @type {(string | undefined)[]} */
  const removed = []
  /** @type {NotificationHost} */
  const port = {
    permission: async () => 'authorized',
    requestPermission: async () => 'authorized',
    deliver: async (notification) => {
      delivered.push(notification)
      return answer()
    },
    remove: async (sessionId) => {
      removed.push(sessionId)
    },
    onClick: () => () => {},
    onForeground: () => () => {}
  }
  return { port, delivered, removed }
}

/** @type {(id: string, status: TurnStatus, extra?: { title?: string, queued?: number, paused?: boolean, activity?: number }) => SessionSummary} */
const summary = (id, status, extra = {}) =>
  partialWire({
    id,
    title: extra.title ?? `Title of ${id}`,
    latestTurnStatus: status,
    lastActivityAtMs: extra.activity ?? CONNECTED_AT,
    queue: {
      entries: Array.from({ length: extra.queued ?? 0 }, (_, index) => ({ id: `q${index}` })),
      paused: !!extra.paused
    }
  })

/** @type {(sessions: SessionSummary[]) => Snapshot} */
const snapshot = (sessions) => partialWire({ sessions, sequence: 1 })

let sequence = 1
/** @type {(update: EngineEvent['update']) => EngineEvent} */
const event = (update) => ({ sequence: ++sequence, update })
/** @type {(id: string, status: TurnStatus, extra?: object) => EngineEvent} */
const sessionChanged = (id, status, extra) => event({ kind: 'sessionChanged', session: summary(id, status, extra) })
/** @type {(sessionId: string, id: string, position: number, status: TurnStatus, settledAtMs?: number | null, patch?: Partial<TurnOverview>) => EngineEvent} */
const turnChanged = (sessionId, id, position, status, settledAtMs = null, patch = {}) =>
  event({
    kind: 'turnChanged',
    sessionId,
    turn: partialWire({ id, sessionId, position, status, settledAtMs, ...patch })
  })
/**
 * A pending Request; `answer` is what the user chose before the provider acknowledged it.
 * @type {(sessionId: string, id: string, question?: boolean, responseSubmitted?: boolean, answer?: string) => EngineEvent}
 */
const requestPending = (sessionId, id, question = false, responseSubmitted = false, answer = undefined) =>
  event(
    partialWire({
      kind: 'requestChanged',
      sessionId,
      request: {
        id,
        turnId: 't',
        status: 'pending',
        responseSubmitted,
        selectedOption: !question && answer ? answer : null,
        question: question
          ? { questions: [], answers: answer ? [{ questionId: 'q', optionIds: [], text: answer }] : null }
          : null
      },
      history: { id }
    })
  )

/**
 * The gate over an observation that started at CONNECTED_AT with the given Sessions.
 * @param {SessionSummary[]} sessions
 * @param {{ answer?: () => 'shown' | 'foreground' | 'notAllowed', preferences?: NotificationPreferences }} options
 */
function observe(sessions, options = {}) {
  const recorded = host(options.answer)
  let preferences = options.preferences ?? { enabled: true, workCompletes: true, inputNeeded: true }
  const gate = new SessionNotifications(recorded.port, () => preferences)
  gate.connected(snapshot(sessions))
  return {
    ...recorded,
    gate,
    /** @param {EngineEvent[]} events */
    send: (...events) => events.forEach((value) => gate.event(value)),
    /** @param {NotificationPreferences} next */
    prefer: (next) => {
      preferences = next
    }
  }
}

/** One Turn working, then settled at `at`, as the engine publishes it. */
const settles = (
  /** @type {string} */ sessionId,
  /** @type {string} */ turnId,
  position = 1,
  at = 2_000,
  status = /** @type {TurnStatus} */ ('completed'),
  /** @type {{ title?: string }} */ extra = {}
) => [
  turnChanged(sessionId, turnId, position, 'working'),
  sessionChanged(sessionId, 'working', extra),
  turnChanged(sessionId, turnId, position, status, at),
  sessionChanged(sessionId, status, extra)
]

test('a completed Turn notifies once with the Session title and a fixed kind title', () => {
  const { send, delivered } = observe([summary('a', 'completed', { title: 'Refactor the parser' })])
  send(...settles('a', 't1', 1, 2_000, 'completed', { title: 'Refactor the parser' }))
  assert.deepEqual(delivered, [
    { sessionId: 'a', kind: 'completion', title: 'Session completed', body: 'Refactor the parser' }
  ])
  // Repeated snapshots of the same settled Turn notify nothing more.
  send(turnChanged('a', 't1', 1, 'completed', 2_000), sessionChanged('a', 'completed'))
  assert.equal(delivered.length, 1)
  // The order the Session and its Turn report does not matter.
  send(turnChanged('a', 't2', 2, 'working'), sessionChanged('a', 'working'), sessionChanged('a', 'completed'))
  assert.equal(delivered.length, 1, 'the Session alone does not say which Turn settled')
  send(turnChanged('a', 't2', 2, 'completed', 3_000))
  assert.equal(delivered.length, 2)
})

// GEN-73 (CP5): the app's own compaction notifies only when it fails; the user's /compact is a Turn like any.
test('an automatic compaction notifies nothing unless it fails', () => {
  const { send, delivered } = observe([summary('a', 'completed'), summary('b', 'completed'), summary('c', 'completed')])
  const compaction = /** @type {(trigger: 'onReturn' | 'manual') => Partial<TurnOverview>} */ (trigger) => ({
    origin: trigger === 'manual' ? 'user' : 'provider',
    compaction: trigger
  })
  send(
    turnChanged('a', 't1', 1, 'working', null, compaction('onReturn')),
    sessionChanged('a', 'working'),
    turnChanged('a', 't1', 1, 'completed', 2_000, compaction('onReturn')),
    sessionChanged('a', 'completed')
  )
  assert.deepEqual(delivered, [], 'a completed automatic compaction is silent')
  send(
    turnChanged('b', 't1', 1, 'working', null, compaction('onReturn')),
    sessionChanged('b', 'working', { queued: 1 }),
    turnChanged('b', 't1', 1, 'failed', 2_000, compaction('onReturn')),
    sessionChanged('b', 'failed', { queued: 1, paused: true })
  )
  send(
    turnChanged('c', 't1', 1, 'working', null, compaction('manual')),
    sessionChanged('c', 'working'),
    turnChanged('c', 't1', 1, 'completed', 2_000, compaction('manual')),
    sessionChanged('c', 'completed')
  )
  assert.deepEqual(
    delivered.map(({ sessionId, kind }) => `${sessionId}:${kind}`),
    ['b:failure', 'c:completion']
  )
})

test('the first observation never notifies, also for a Turn that settled before it', () => {
  const { send, delivered } = observe([summary('a', 'completed'), summary('b', 'failed')])
  // A late update of a Turn that settled before the observation started.
  send(turnChanged('a', 'old', 3, 'completed', CONNECTED_AT - 10), sessionChanged('a', 'completed'))
  send(turnChanged('b', 'old', 4, 'failed', CONNECTED_AT - 10), sessionChanged('b', 'failed'))
  // A Session restored from the archive reports only itself.
  send(sessionChanged('c', 'completed'))
  // A Request event for a Session never observed.
  send(requestPending('unknown', 'r1'))
  assert.deepEqual(delivered, [])
})

test('a Turn the user stopped never notifies, even when the provider completes it first', () => {
  const { send, delivered } = observe([summary('a', 'completed'), summary('b', 'completed')])
  send(
    turnChanged('a', 't1', 1, 'working'),
    sessionChanged('a', 'working'),
    turnChanged('a', 't1', 1, 'stopping'),
    sessionChanged('a', 'stopping'),
    turnChanged('a', 't1', 1, 'completed', 2_000),
    sessionChanged('a', 'completed')
  )
  send(...settles('b', 't1', 1, 2_000, 'interrupted'))
  assert.deepEqual(delivered, [])
})

test('a Turn stopping when the connection started never notifies completion', () => {
  const { send, delivered } = observe([summary('a', 'stopping')])
  send(sessionChanged('a', 'completed'), turnChanged('a', 't1', 1, 'completed', 2_000))
  assert.deepEqual(delivered, [])
  send(...settles('a', 't2', 2, 3_000))
  assert.equal(delivered.length, 1, 'the next Turn notifies again')
})

test('settlements committed after the snapshot notify, whenever they arrive', () => {
  // Changes buffered while the connection started may settle before the window receives the
  // snapshot; a new Session's first Turn can fail at admission in the same change as its creation.
  const { send, delivered } = observe([summary('a', 'working', { activity: 400 })])
  send(turnChanged('a', 't1', 1, 'completed', 500), sessionChanged('a', 'completed'))
  send(sessionChanged('n', 'failed'), turnChanged('n', 'n1', 1, 'failed', 600))
  assert.deepEqual(
    delivered.map(({ sessionId, kind }) => ({ sessionId, kind })),
    [
      { sessionId: 'a', kind: 'completion' },
      { sessionId: 'n', kind: 'failure' }
    ]
  )
})

test('a Turn a usage limit stopped notifies usage limit, and again when its resumed work completes', () => {
  const { send, delivered } = observe([summary('a', 'completed')])
  send(
    turnChanged('a', 't1', 1, 'working'),
    sessionChanged('a', 'working'),
    turnChanged('a', 't1', 1, 'failed', 2_000, { limit: { resetsAtMs: 9_000 } }),
    sessionChanged('a', 'failed')
  )
  assert.deepEqual(
    delivered.map(({ kind, title, body }) => ({ kind, title, body })),
    [{ kind: 'usageLimit', title: 'Usage limit reached', body: 'Title of a' }]
  )
  send(
    turnChanged('a', 't1', 1, 'working'),
    sessionChanged('a', 'working'),
    turnChanged('a', 't1', 1, 'completed', 4_000),
    sessionChanged('a', 'completed')
  )
  assert.deepEqual(
    delivered.map(({ kind }) => kind),
    ['usageLimit', 'completion']
  )
})

test('a failed Turn notifies failure, not completion', () => {
  const { send, delivered } = observe([summary('a', 'completed')])
  send(...settles('a', 't1', 1, 2_000, 'failed'))
  assert.deepEqual(
    delivered.map(({ kind, title }) => ({ kind, title })),
    [{ kind: 'failure', title: 'Session failed' }]
  )
  send(sessionChanged('a', 'failed'), turnChanged('a', 't1', 1, 'failed', 2_000))
  assert.equal(delivered.length, 1)
})

test('a completed Turn whose queued message starts next waits until the Session is idle', () => {
  const { send, delivered } = observe([summary('a', 'completed')])
  send(
    turnChanged('a', 't1', 1, 'working'),
    sessionChanged('a', 'working', { queued: 1 }),
    turnChanged('a', 't1', 1, 'completed', 2_000),
    sessionChanged('a', 'completed', { queued: 1 }),
    turnChanged('a', 't2', 2, 'working'),
    sessionChanged('a', 'working')
  )
  assert.deepEqual(delivered, [])
  send(turnChanged('a', 't2', 2, 'completed', 3_000), sessionChanged('a', 'completed'))
  assert.equal(delivered.length, 1)
})

test('each new approval or question notifies once; an answered one does not', () => {
  const { send, delivered } = observe([summary('a', 'working')])
  send(requestPending('a', 'r1'), requestPending('a', 'r1'), sessionChanged('a', 'working'))
  send(requestPending('a', 'r2', true))
  send(requestPending('a', 'r3', false, true))
  // Answered in the window: the engine keeps it pending until the provider acknowledges it.
  send(requestPending('a', 'r4', false, false, 'approve'), requestPending('a', 'r5', true, false, 'Yes'))
  assert.deepEqual(
    delivered.map(({ kind, title, body }) => ({ kind, title, body })),
    [
      { kind: 'approval', title: 'Approval needed', body: 'Title of a' },
      { kind: 'question', title: 'Input needed', body: 'Title of a' }
    ]
  )
})

test('a Request handled before its Turn was first seen does not notify again', () => {
  const { send, delivered } = observe([summary('a', 'working')])
  send(requestPending('a', 'r1'), turnChanged('a', 't1', 1, 'working'), requestPending('a', 'r1'))
  assert.equal(delivered.length, 1)
  send(turnChanged('a', 't2', 2, 'working'), requestPending('a', 'r1'))
  assert.equal(delivered.length, 2, 'a newer Turn starts its own Requests')
})

test('an archived or deleted Session never notifies and its shown notification goes', () => {
  const { send, delivered, removed } = observe([summary('a', 'working'), summary('b', 'working')])
  send(event({ kind: 'sessionArchived', sessionId: 'a' }), event({ kind: 'sessionRemoved', sessionId: 'b' }))
  send(turnChanged('a', 't1', 1, 'completed', 2_000), sessionChanged('a', 'completed'))
  send(requestPending('b', 'r1'))
  assert.deepEqual(removed, ['a', 'b'])
  // Archived and then restored, a Session starts a new observation.
  assert.deepEqual(delivered, [])
})

test("a delegated child stays silent on its task work, and notifies the user's own work there and all work once its parent is gone", () => {
  /** A delegated child's summary, of `parent`. */
  const child = (/** @type {string} */ id, /** @type {string} */ parent, /** @type {TurnStatus} */ status) =>
    partialWire({ ...summary(id, status), delegatedBy: { parentSessionId: parent, taskId: `task-of-${id}` } })
  const childChanged = (/** @type {string} */ id, /** @type {string} */ parent, /** @type {TurnStatus} */ status) =>
    event({ kind: 'sessionChanged', session: child(id, parent, status) })
  /**
   * One Turn of a child started by `sender`'s agent (a task's brief or a later message), or by the
   * user's own message when `sender` is null, then settled.
   * @param {string} id @param {string} parent @param {string} turnId @param {number} position
   * @param {string | null} sender @param {TurnStatus} status @param {Partial<TurnOverview>} patch
   */
  const childTurn = (id, parent, turnId, position, sender, status, patch = {}) => {
    const userMessage = partialWire({ id: `${turnId}-user`, kind: 'userMessage', senderSessionId: sender ?? undefined })
    const started = { origin: /** @type {const} */ ('user'), userMessage }
    return [
      turnChanged(id, turnId, position, 'working', null, started),
      childChanged(id, parent, 'working'),
      turnChanged(id, turnId, position, status, 1_000 + position * 1_000, { ...started, ...patch }),
      childChanged(id, parent, status)
    ]
  }
  const { send, delivered } = observe([
    summary('parent', 'completed'),
    summary('gone', 'completed'),
    child('child', 'parent', 'working'),
    child('orphan', 'gone', 'working')
  ])
  const kinds = () => delivered.map(({ sessionId, kind }) => `${sessionId}:${kind}`)

  // Its task's work reaches the parent, whose own Turn notifies: the child is silent.
  send(...childTurn('child', 'parent', 'c1', 1, 'parent', 'completed'))
  send(...childTurn('child', 'parent', 'c2', 2, 'parent', 'failed'))
  assert.deepEqual(kinds(), [])

  // The user's own message there, after the task settled, is ordinary work and notifies.
  send(...childTurn('child', 'parent', 'c3', 3, null, 'completed'))
  assert.deepEqual(kinds(), ['child:completion'])
  // The parent's agent messaging it again starts a new task: silent again.
  send(...childTurn('child', 'parent', 'c4', 4, 'parent', 'completed'))
  assert.deepEqual(kinds(), ['child:completion'])

  // Once its parent is archived or deleted, nothing else leads to it: it notifies as any Session.
  send(event({ kind: 'sessionArchived', sessionId: 'parent' }), event({ kind: 'sessionRemoved', sessionId: 'gone' }))
  send(...childTurn('child', 'parent', 'c5', 5, 'parent', 'failed', { limit: { resetsAtMs: 99_000 } }))
  send(...childTurn('orphan', 'gone', 'o1', 1, 'gone', 'failed'))
  send(...childTurn('orphan', 'gone', 'o2', 2, 'gone', 'completed'))
  assert.deepEqual(kinds(), ['child:completion', 'child:usageLimit', 'orphan:failure', 'orphan:completion'])
})

test("a child's Request notifies once: the parent's Turn its notice started notifies no completion", () => {
  const child = partialWire({
    ...summary('child', 'working'),
    delegatedBy: { parentSessionId: 'parent', taskId: 'task' }
  })
  const { send, delivered } = observe([summary('parent', 'completed'), child])
  const kinds = () => delivered.map(({ sessionId, kind }) => `${sessionId}:${kind}`)
  const parentTurn = (
    /** @type {string} */ id,
    /** @type {number} */ position,
    /** @type {string | undefined} */ sender
  ) => {
    const started = {
      origin: /** @type {const} */ ('user'),
      userMessage: partialWire({ id: `${id}-user`, kind: 'userMessage', senderSessionId: sender })
    }
    return [
      turnChanged('parent', id, position, 'working', null, started),
      sessionChanged('parent', 'working'),
      turnChanged('parent', id, position, 'completed', 1_000 + position * 1_000, started),
      sessionChanged('parent', 'completed')
    ]
  }

  // The child asks: one notification, which opens the parent.
  send(requestPending('child', 'r1'))
  assert.deepEqual(kinds(), ['parent:approval'])
  // The notice that the child asks starts the parent's agent, which ends its Turn: nothing more.
  send(...parentTurn('p1', 1, 'child'))
  assert.deepEqual(kinds(), ['parent:approval'])
  // Another Session's agent, or the user, starting the parent's work notifies as before.
  send(...parentTurn('p2', 2, 'other'))
  send(...parentTurn('p3', 3, undefined))
  assert.deepEqual(kinds(), ['parent:approval', 'parent:completion', 'parent:completion'])
})

test('an event while the app is in front is consumed, not replayed in the background', () => {
  let front = true
  const { send, delivered } = observe([summary('a', 'completed')], {
    answer: () => (front ? 'foreground' : 'shown')
  })
  send(...settles('a', 't1'), requestPending('a', 'r1'))
  assert.equal(delivered.length, 2, 'the host is asked and shows nothing in front')
  front = false
  send(turnChanged('a', 't1', 1, 'completed', 2_000), sessionChanged('a', 'completed'), requestPending('a', 'r1'))
  assert.equal(delivered.length, 2)
})

test('with the master or a category off nothing of it is delivered, and turning it on replays nothing', () => {
  const { send, delivered, prefer } = observe([summary('a', 'completed')], {
    preferences: { enabled: true, workCompletes: false, inputNeeded: true }
  })
  send(...settles('a', 't1'), requestPending('a', 'r1'))
  assert.deepEqual(
    delivered.map(({ kind }) => kind),
    ['approval']
  )
  prefer({ enabled: false, workCompletes: true, inputNeeded: true })
  send(...settles('a', 't2', 2, 3_000), requestPending('a', 'r2'))
  prefer({ enabled: true, workCompletes: true, inputNeeded: true })
  send(sessionChanged('a', 'completed'), requestPending('a', 'r2'))
  assert.equal(delivered.length, 1)
})

test('a reconnect starts a fresh observation', () => {
  const { gate, send, delivered } = observe([summary('a', 'working')])
  gate.resync()
  send(...settles('a', 't1'))
  assert.deepEqual(delivered, [], 'events between a gap and its snapshot are not observed')
  gate.connected(snapshot([summary('a', 'completed', { activity: 2_000 })]))
  // A late update of the Turn that settled during the gap is part of the new snapshot.
  send(turnChanged('a', 't1', 1, 'completed', 2_000), sessionChanged('a', 'completed', { activity: 2_000 }))
  assert.deepEqual(delivered, [])
  send(...settles('a', 't2', 2, 3_000))
  assert.equal(delivered.length, 1)
})

/** The settings source over a host whose permission the test sets, and recorded saves. */
function settingsWith(/** @type {string} */ initial, granted = 'authorized') {
  let permission = initial
  let asks = 0
  /** Whether the page said it was asking macOS while macOS was asked. */
  let askingShown = false
  /** @type {(string | undefined)[]} */
  const removed = []
  /** @type {import('../../apps/desktop/src/generated/contracts.ts').Command[]} */
  const saves = []
  let refuse = false
  /** @type {NotificationHost} */
  const port = {
    permission: async () => /** @type {any} */ (permission),
    requestPermission: async () => {
      asks++
      askingShown = settings.read().asking
      permission = granted
      return /** @type {any} */ (permission)
    },
    deliver: async () => 'shown',
    remove: async (sessionId) => {
      removed.push(sessionId)
    },
    onClick: () => () => {},
    onForeground: () => () => {}
  }
  let id = 0
  const settings = new RealNotificationSettings(
    async (command) => {
      saves.push(command)
      return {
        commandId: command.commandId,
        accepted: !refuse,
        sessionId: null,
        turnId: null,
        projectId: null,
        error: refuse ? 'Settings storage is read-only.' : null
      }
    },
    () => `c${++id}`,
    port
  )
  return {
    settings,
    saves,
    removed,
    asks: () => asks,
    askingShown: () => askingShown,
    refuse: () => {
      refuse = true
    },
    withdraw: () => {
      permission = 'denied'
    }
  }
}

test('turning notifications on asks macOS once and saves only when allowed', async () => {
  const allowed = settingsWith('notDetermined')
  await setImmediate()
  assert.equal(allowed.settings.read().permission, 'notDetermined')
  assert.equal((await allowed.settings.setEnabled(true)).accepted, true)
  assert.equal(allowed.asks(), 1)
  assert.equal(allowed.askingShown(), true, 'the page says it is asking while macOS asks')
  assert.deepEqual(allowed.settings.read(), {
    preferences: { enabled: true, workCompletes: true, inputNeeded: true },
    permission: 'authorized',
    asking: false
  })
  const saved = allowed.saves.at(-1)
  assert.deepEqual(saved?.kind === 'saveSetting' ? saved.setting : saved, {
    key: 'notifications',
    value: { enabled: true, workCompletes: true, inputNeeded: true }
  })
  assert.deepEqual(allowed.settings.preferences(), { enabled: true, workCompletes: true, inputNeeded: true })

  for (const [initial, granted] of [
    ['notDetermined', 'denied'],
    ['denied', 'authorized'],
    ['unavailable', 'authorized']
  ]) {
    const refused = settingsWith(initial, granted)
    assert.equal((await refused.settings.setEnabled(true)).accepted, true, 'nothing failed; the page says why')
    assert.equal(refused.asks(), initial === 'notDetermined' ? 1 : 0, 'macOS is asked only while not determined')
    assert.deepEqual(refused.saves, [])
    assert.equal(refused.settings.read().preferences.enabled, false)
    assert.equal(refused.settings.read().permission, initial === 'notDetermined' ? granted : initial)
  }
})

test('turning notifications off saves and removes shown notifications; a refused save shows the saved value', async () => {
  const source = settingsWith('authorized')
  source.settings.snapshot(
    partialWire({ sequence: 3, settings: [{ key: 'notifications', value: { enabled: true, workCompletes: false } }] })
  )
  assert.deepEqual(source.settings.read().preferences, { enabled: true, workCompletes: false, inputNeeded: true })
  await source.settings.setEnabled(false)
  assert.deepEqual(source.removed, [undefined])
  assert.equal(source.settings.preferences().enabled, false)
  source.refuse()
  const refused = await source.settings.setCategories({ workCompletes: true })
  assert.equal(refused.accepted, false)
  assert.deepEqual(source.settings.read().preferences, { enabled: false, workCompletes: false, inputNeeded: true })
})

test('an older permission read never replaces a newer answer', async () => {
  /** @type {((permission: string) => void)[]} */
  const reads = []
  /** @type {NotificationHost} */
  const port = {
    permission: () => new Promise((resolve) => reads.push(/** @type {any} */ (resolve))),
    requestPermission: async () => 'authorized',
    deliver: async () => 'shown',
    remove: async () => {},
    onClick: () => () => {},
    onForeground: () => () => {}
  }
  const settings = new RealNotificationSettings(
    async (command) => ({
      commandId: command.commandId,
      accepted: true,
      sessionId: null,
      turnId: null,
      projectId: null,
      error: null
    }),
    () => 'c',
    port
  )
  // The startup read is still out when turning on reads and asks macOS.
  const enabling = settings.setEnabled(true)
  reads[1]('notDetermined')
  await enabling
  assert.equal(settings.read().permission, 'authorized')
  reads[0]('notDetermined')
  await setImmediate()
  assert.equal(settings.read().permission, 'authorized')
})
