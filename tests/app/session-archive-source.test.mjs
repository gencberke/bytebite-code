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
const { RealInactivityArchive } = await importRealSource(
  () => import('../../apps/desktop/src/real-source/inactivity-archive-setting.ts')
)

const archivedRow = (sessionId, archivedAtMs) => ({
  sessionId,
  title: sessionId,
  projectId: null,
  projectName: null,
  workspace: '/work',
  archivedAtMs,
  reason: 'manual'
})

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

test('Retry after a failed reread of the shown list reads it again from the start', async () => {
  const engine = new ScriptedEngine({ sessions: [] })
  let rows = [archivedRow('first', 1)]
  let failReads = 0
  engine.handlers.set('read_archived_sessions', () => {
    if (failReads > 0) {
      failReads--
      throw new Error('The archive could not be read.')
    }
    return { sessions: rows, nextCursor: null }
  })
  connectTransport(engine)
  try {
    const archive = createRealSessionArchive()
    archive.openArchived()
    await settle()
    assert.equal(archive.readArchived().status, 'ready')
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['first']
    )

    // A newly archived Session rereads the list; that read fails and keeps what was shown.
    rows = [archivedRow('second', 2), archivedRow('first', 1)]
    failReads = 1
    archive.event({ sequence: 1, update: { kind: 'sessionArchived', sessionId: 'second' } })
    await settle()
    assert.equal(archive.readArchived().status, 'ready')
    assert.equal(archive.readArchived().error, 'The archive could not be read.')

    // Retry repeats the reread rather than asking for a next page there is none of.
    archive.retryArchived()
    await settle()
    assert.equal(archive.readArchived().error, undefined)
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['second', 'first']
    )
  } finally {
    disconnectTransport()
  }
})

test('a restore failure leaves with its row when the Session is restored elsewhere or archived again', async () => {
  const engine = new ScriptedEngine({ sessions: [sessionSummary('first'), sessionSummary('second')] })
  engine.decide = (command) => (command.kind === 'restoreSession' ? 'Settings storage is read-only.' : undefined)
  let rows = [archivedRow('first', 2), archivedRow('second', 1)]
  engine.handlers.set('read_archived_sessions', () => ({ sessions: rows, nextCursor: null }))
  connectTransport(engine)
  try {
    const archive = createRealSessionArchive()
    archive.openArchived()
    await settle()
    await archive.restore('first')
    await archive.restore('second')
    assert.deepEqual(Object.keys(archive.readArchived().restoreErrors).sort(), ['first', 'second'])

    // Restored from another window: the row and its failure leave together.
    archive.event({ sequence: 1, update: { kind: 'sessionChanged', session: sessionSummary('first') } })
    // Restored and archived again in between: the reread no longer lists the old failure's row state.
    rows = [archivedRow('third', 3)]
    archive.event({ sequence: 2, update: { kind: 'sessionArchived', sessionId: 'third' } })
    await settle()
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['third']
    )
    assert.deepEqual(archive.readArchived().restoreErrors, {})

    // When it is archived again, its row does not come back with yesterday's failure.
    rows = [archivedRow('second', 4), archivedRow('third', 3)]
    archive.event({ sequence: 3, update: { kind: 'sessionArchived', sessionId: 'second' } })
    await settle()
    assert.deepEqual(archive.readArchived().restoreErrors, {})
  } finally {
    disconnectTransport()
  }
})

test('the archived count follows archive, deletion and restore while watched, and Settings and the sidebar share the list', async () => {
  const engine = new ScriptedEngine({ sessions: [sessionSummary('first'), sessionSummary('second')] })
  let rows = [archivedRow('first', 2), archivedRow('second', 1)]
  /** @type {Array<{ cursor: string | null; limit: number | null }>} */
  const reads = []
  engine.handlers.set('read_archived_sessions', (args) => {
    const query = /** @type {{ cursor: string | null; limit: number | null }} */ (
      /** @type {{ query: unknown }} */ (args).query
    )
    reads.push(query)
    return { sessions: rows.slice(0, query.limit ?? 50), nextCursor: null, total: rows.length }
  })
  connectTransport(engine)
  try {
    const archive = createRealSessionArchive()
    assert.equal(archive.readArchivedCount(), undefined, 'nothing is read until the count is watched')
    const release = archive.watchArchivedCount()
    await settle()
    assert.equal(archive.readArchivedCount(), 2)
    assert.deepEqual(reads.at(-1), { cursor: null, limit: 1 }, 'the count reads one row, not the list')

    rows = [archivedRow('third', 3), ...rows]
    archive.event({ sequence: 1, update: { kind: 'sessionArchived', sessionId: 'third' } })
    await settle()
    assert.equal(archive.readArchivedCount(), 3, 'an archive counts')

    rows = rows.filter((row) => row.sessionId !== 'second')
    archive.event({ sequence: 2, update: { kind: 'sessionRemoved', sessionId: 'second' } })
    await settle()
    assert.equal(archive.readArchivedCount(), 2, 'a deleted archived Session leaves the count')

    // Restored from its own composer, with no list open.
    rows = rows.filter((row) => row.sessionId !== 'first')
    await archive.restore('first')
    await settle()
    assert.equal(archive.readArchivedCount(), 1, 'a restore leaves the count')

    // The sidebar holds the list; Settings opens and closes it over the sidebar.
    archive.openArchived()
    archive.openArchived()
    await settle()
    archive.closeArchived()
    assert.equal(archive.readArchived().status, 'ready', "Settings' close leaves the sidebar's list open")
    archive.closeArchived()
    assert.equal(archive.readArchived().status, 'closed')

    release()
    const before = reads.length
    archive.event({ sequence: 3, update: { kind: 'sessionArchived', sessionId: 'fourth' } })
    await settle()
    assert.equal(reads.length, before, 'no one watches, so nothing is read')
  } finally {
    disconnectTransport()
  }
})

test('an accepted save of the inactivity period does not undo a newer period another window saved', async () => {
  /** @type {(receipt: import('../../apps/desktop/src/generated/contracts.ts').CommandReceipt) => void} */
  let resolve = () => {}
  let ids = 0
  const setting = new RealInactivityArchive(
    () => new Promise((done) => (resolve = done)),
    () => `command-${++ids}`
  )
  setting.snapshot({ sequence: 1, settings: [] })
  const save = setting.choose(7)
  assert.equal(setting.read(), 7)
  await settle()
  // The store commits this save, then another window's: both events arrive before the receipt.
  setting.setting(2, 7)
  setting.setting(3, 30)
  resolve({ commandId: 'command-1', accepted: true, sessionId: null, turnId: null, projectId: null, error: null })
  await save
  assert.equal(setting.read(), 30)
})

test('a restore or delete during a reread drops the stale page, and a burst of archives coalesces into one trailing reread', async () => {
  const engine = new ScriptedEngine({ sessions: [sessionSummary('first'), sessionSummary('second')] })
  let rows = [archivedRow('first', 2), archivedRow('second', 1)]
  /** @type {Array<(page: { sessions: typeof rows; nextCursor: null }) => void>} */
  const reads = []
  engine.handlers.set(
    'read_archived_sessions',
    () =>
      new Promise((resolve) => {
        reads.push(resolve)
      })
  )
  connectTransport(engine)
  try {
    const archive = createRealSessionArchive()
    archive.openArchived()
    await settle()
    assert.equal(reads.length, 1)
    reads.shift()({ sessions: rows, nextCursor: null })
    await settle()

    // A burst of sessionArchived events while a reread is in flight starts only one trailing read.
    archive.event({ sequence: 1, update: { kind: 'sessionArchived', sessionId: 'third' } })
    archive.event({ sequence: 2, update: { kind: 'sessionArchived', sessionId: 'fourth' } })
    archive.event({ sequence: 3, update: { kind: 'sessionArchived', sessionId: 'fifth' } })
    await settle()
    assert.equal(reads.length, 1, 'concurrent archive events coalesce while a reread is in flight')

    // Meanwhile first is restored: the in-flight reread holds an older snapshot that still lists first.
    archive.event({ sequence: 4, update: { kind: 'sessionChanged', session: sessionSummary('first') } })
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['second']
    )

    // The older reread resolves with first still present; it must be dropped and replaced by one fresh read.
    reads.shift()({
      sessions: [archivedRow('third', 3), archivedRow('first', 2), archivedRow('second', 1)],
      nextCursor: null
    })
    await settle()
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['second'],
      'the stale reread does not put the restored Session back'
    )
    assert.equal(reads.length, 1, 'exactly one trailing reread follows the burst and restore')
    reads.shift()({
      sessions: [archivedRow('fifth', 5), archivedRow('fourth', 4), archivedRow('third', 3), archivedRow('second', 1)],
      nextCursor: null
    })
    await settle()
    assert.deepEqual(
      archive.readArchived().sessions.map((row) => row.sessionId),
      ['fifth', 'fourth', 'third', 'second']
    )
  } finally {
    disconnectTransport()
  }
})
