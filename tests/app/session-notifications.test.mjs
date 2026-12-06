import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionNotifications } from '../../apps/desktop/src/app/session-notifications.ts'
import { RealNotificationSettings } from '../../apps/desktop/src/real-source/notification-settings.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { EngineEvent, SessionSummary, Snapshot, TurnOverview, TurnStatus } from '../../apps/desktop/src/generated/contracts.ts' */
/** @import { NotificationHost, NotificationPreferences, SessionNotification } from '../../apps/desktop/src/app-source/notifications-source.ts' */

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

/** @type {(id: string, status: TurnStatus, extra?: { title?: string, queued?: number, paused?: boolean }) => SessionSummary} */
const summary = (id, status, extra = {}) =>
  partialWire({
    id,
    title: extra.title ?? `Title of ${id}`,
    latestTurnStatus: status,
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
/** @type {(sessionId: string, id: string, position: number, status: TurnStatus, settledAtMs?: number | null) => EngineEvent} */
const turnChanged = (sessionId, id, position, status, settledAtMs = null) =>
  event({ kind: 'turnChanged', sessionId, turn: partialWire({ id, sessionId, position, status, settledAtMs }) })
/** @type {(sessionId: string, id: string, question?: boolean, responseSubmitted?: boolean) => EngineEvent} */
const requestPending = (sessionId, id, question = false, responseSubmitted = false) =>
  event(
    partialWire({
      kind: 'requestChanged',
      sessionId,
      request: { id, turnId: 't', status: 'pending', responseSubmitted, question: question ? { questions: [] } : null },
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
  const gate = new SessionNotifications(
    recorded.port,
    () => preferences,
    () => CONNECTED_AT
  )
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

test('the first observation never notifies, also for a Turn that settled before it', () => {
  const { send, delivered } = observe([summary('a', 'completed'), summary('b', 'failed')])
  // A late update of a Turn that settled before the observation started.
  send(turnChanged('a', 'old', 3, 'completed', CONNECTED_AT - 10), sessionChanged('a', 'completed'))
  send(turnChanged('b', 'old', 4, 'failed', CONNECTED_AT - 10), sessionChanged('b', 'failed'))
  // A Session first seen after the observation started, already settled.
  send(sessionChanged('c', 'completed'), turnChanged('c', 'old', 1, 'completed', CONNECTED_AT - 5))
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
  assert.deepEqual(
    delivered.map(({ kind, title, body }) => ({ kind, title, body })),
    [
      { kind: 'approval', title: 'Approval needed', body: 'Title of a' },
      { kind: 'question', title: 'Input needed', body: 'Title of a' }
    ]
  )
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
  gate.connected(snapshot([summary('a', 'completed')]))
  send(...settles('a', 't2', 2, 3_000))
  assert.equal(delivered.length, 1)
})

/** The settings source over a host whose permission the test sets, and recorded saves. */
function settingsWith(/** @type {string} */ initial, granted = 'authorized') {
  let permission = initial
  let asks = 0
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
  const asking = allowed.settings.setEnabled(true)
  assert.equal(allowed.settings.read().asking, true)
  assert.equal((await asking)?.accepted, true)
  assert.equal(allowed.asks(), 1)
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
