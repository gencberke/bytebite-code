import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  ScriptedEngine,
  connectTransport,
  disconnectTransport,
  importRealSource,
  openRealController,
  sessionSummary,
  settle
} from './scripted-engine-connection.ts'

const { createRealSessionArchive } = await importRealSource(
  () => import('../../apps/desktop/src/real-source/session-archive-source.ts')
)

test('archive commands, the archived list and the inactivity period travel the host seam', async () => {
  const engine = new ScriptedEngine({ sessions: [sessionSummary('busy'), sessionSummary('quiet')] })
  engine.decide = (command) =>
    command.kind === 'archiveSession' && command.sessionId === 'busy'
      ? 'This Session has a working Turn. Stop it or wait for it to finish, then archive.'
      : undefined
  const row = (sessionId, archivedAtMs) => ({
    sessionId,
    title: sessionId,
    projectId: null,
    projectName: null,
    workspace: '/work',
    archivedAtMs,
    reason: 'manual'
  })
  const pages = {
    first: { sessions: [row('newest', 3), row('middle', 2)], nextCursor: '2:middle' },
    '2:middle': { sessions: [row('oldest', 1)], nextCursor: null }
  }
  engine.handlers.set(
    'read_archived_sessions',
    ({ query }) =>
      pages[
        /** @type {import('../../apps/desktop/src/generated/contracts.ts').ArchivedSessionQuery} */ (query).cursor ??
          'first'
      ]
  )
  let saved = []
  engine.handlers.set('read_settings', () => ({ sequence: 1, settings: saved }))
  connectTransport(engine)
  try {
    const archive = createRealSessionArchive()

    const refused = await archive.archive('busy')
    assert.equal(refused.accepted, false)
    assert.equal(refused.error, 'This Session has a working Turn. Stop it or wait for it to finish, then archive.')
    assert.equal((await archive.archive('quiet')).accepted, true)
    assert.equal((await archive.restore('quiet')).accepted, true)
    assert.equal((await archive.setInactivityPeriod(7)).accepted, true)
    assert.equal((await archive.setInactivityPeriod(null)).accepted, true)
    assert.deepEqual(
      engine.dispatched.map(({ commandId, ...command }) => (assert.ok(commandId), command)),
      [
        { kind: 'archiveSession', sessionId: 'busy' },
        { kind: 'archiveSession', sessionId: 'quiet' },
        { kind: 'restoreSession', sessionId: 'quiet' },
        { kind: 'setInactivityArchive', days: 7 },
        { kind: 'setInactivityArchive', days: null }
      ]
    )
    assert.equal(new Set(engine.dispatched.map((command) => command.commandId)).size, 5)

    // Following each page's cursor reads the whole list, newest archived first.
    const ids = []
    let cursor = null
    do {
      const page = await archive.listArchived(cursor, 2)
      ids.push(...page.sessions.map((session) => session.sessionId))
      cursor = page.nextCursor
    } while (cursor)
    assert.deepEqual(ids, ['newest', 'middle', 'oldest'])
    assert.deepEqual(
      engine.calls.filter((call) => call.name === 'read_archived_sessions').map((call) => call.args.query),
      [
        { cursor: null, limit: 2 },
        { cursor: '2:middle', limit: 2 }
      ]
    )

    // The period reads as the engine applies it: anything but 1 to 90 whole days is Off.
    assert.equal(await archive.readInactivityPeriod(), null)
    for (const [value, days] of [
      [7, 7],
      [1, 1],
      [90, 90],
      [0, null],
      [91, null],
      [7.5, null],
      ['7', null]
    ]) {
      saved = [{ key: 'general.archiveAfterInactiveDays', value }]
      assert.equal(await archive.readInactivityPeriod(), days, `saved ${JSON.stringify(value)}`)
    }
  } finally {
    disconnectTransport()
  }
})

test('an archived Session leaves the Session list and a restored one returns', async () => {
  const engine = new ScriptedEngine({ sessions: [sessionSummary('second'), sessionSummary('first')] })
  const { controller, close } = await openRealController(engine)
  try {
    assert.deepEqual(controller.frame.read().sessionIds, ['second', 'first'])
    engine.emit({ kind: 'sessionArchived', sessionId: 'first' })
    await settle()
    assert.deepEqual(controller.frame.read().sessionIds, ['second'])
    engine.emit({ kind: 'sessionChanged', session: sessionSummary('first', { restoredAtMs: 10 }) })
    await settle()
    assert.deepEqual(new Set(controller.frame.read().sessionIds), new Set(['first', 'second']))
  } finally {
    close()
  }
})
