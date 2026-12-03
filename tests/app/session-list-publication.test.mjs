import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, sessionSummary, settle } from './scripted-engine-connection.ts'

test('draft changes leave unrelated saved Session descriptors untouched', async () => {
  const engine = new ScriptedEngine({
    sessions: Array.from({ length: 20 }, (_, index) => sessionSummary(`saved-${index}`))
  })
  engine.addSession('current')
  let unrelatedReads = 0
  const initial = engine.snapshot.sessions.map((session) => {
    const { id } = session
    return id === 'current'
      ? session
      : {
          ...session,
          get id() {
            unrelatedReads++
            return id
          }
        }
  })
  engine.snapshot = { ...engine.snapshot, sessions: initial }
  const { controller, close } = await openRealController(engine)
  try {
    const originalIds = controller.frame.read().sessionIds
    assert.deepEqual(
      originalIds,
      initial.map(({ id }) => id)
    )
    unrelatedReads = 0
    controller.setDraft('Unsaved new Session')
    assert.equal(controller.composer.readDraft(), 'Unsaved new Session')
    assert.equal(unrelatedReads, 0, 'typing in a new Session does not visit saved Sessions')
    assert.equal(controller.frame.read().sessionIds, originalIds)

    await controller.select('current')
    await settle()
    const frame = controller.frame.read()
    let notifications = 0
    const unsubscribe = controller.frame.subscribe(() => notifications++)
    unrelatedReads = 0
    controller.setDraft('Message in the selected Session')
    assert.equal(controller.composer.readDraft(), 'Message in the selected Session')
    assert.equal(unrelatedReads, 0, 'typing in an open Session does not visit other saved Sessions')
    assert.equal(controller.frame.read(), frame)
    assert.equal(notifications, 0)
    unsubscribe()

    engine.emit({
      kind: 'sessionChanged',
      session: sessionSummary('current', { continuationUnavailableReason: 'Session is read-only' })
    })
    assert.equal(controller.frame.read().sessionIds, originalIds)
    assert.deepEqual(controller.block, { kind: 'engine', reason: 'Session is read-only', continuable: false })

    const added = sessionSummary('added')
    engine.emit({ kind: 'sessionChanged', session: added })
    assert.deepEqual(controller.frame.read().sessionIds, ['added', ...originalIds])
    assert.deepEqual(controller.block, { kind: 'engine', reason: 'Session is read-only', continuable: false })
    engine.emit({ kind: 'sessionRemoved', sessionId: 'saved-0' })
    assert.deepEqual(controller.frame.read().sessionIds, ['added', ...originalIds.slice(1)])

    // A complete replacement may put the same Sessions in another order.
    engine.snapshot = {
      ...engine.snapshot,
      epoch: 'epoch-2',
      sessions: [initial.at(-1), added, ...initial.slice(1, -1)]
    }
    engine.resync()
    await settle()
    assert.deepEqual(controller.frame.read().sessionIds, ['current', 'added', ...originalIds.slice(1, -1)])
    assert.equal(controller.block, undefined)
  } finally {
    close()
  }
})

test('the sidebar records when this run saw a Session read and forgets it once the Session is unread again', async (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: 5_000 })
  const engine = new ScriptedEngine({
    sessions: [sessionSummary('finished', { unread: true }), sessionSummary('other')]
  })
  const { controller, close } = await openRealController(engine)
  try {
    assert.deepEqual(controller.sidebar.read().readAtMs, {}, 'a Session read before this run has no time')
    t.mock.timers.setTime(9_000)
    engine.emit({ kind: 'sessionChanged', session: sessionSummary('finished', { unread: false }) })
    assert.deepEqual(controller.sidebar.read().readAtMs, { finished: 9_000 })
    t.mock.timers.setTime(12_000)
    engine.emit({ kind: 'sessionChanged', session: sessionSummary('other', { title: 'Renamed' }) })
    assert.deepEqual(controller.sidebar.read().readAtMs, { finished: 9_000 }, 'a later change keeps the time')
    engine.emit({ kind: 'sessionChanged', session: sessionSummary('finished', { unread: true }) })
    assert.deepEqual(controller.sidebar.read().readAtMs, {}, 'unread again forgets it')
  } finally {
    close()
  }
})
