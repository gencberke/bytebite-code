import assert from 'node:assert/strict'
import { test } from 'node:test'
import { changesOpenItem } from '../../apps/desktop/src/screens/side-panel-mapping.ts'
import {
  RealWorkspaceChanges,
  WorkspaceChangeReads
} from '../../apps/desktop/src/real-source/workspace-changes-source.ts'
import { turnOverview } from './scripted-engine-connection.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { WirePart } from './wire-fixture.ts' */
/** @import { SessionSummary, WorkspaceChangesData, WorkspaceChangesSnapshot } from '../../apps/desktop/src/generated/contracts.ts' */
/** @typedef {Extract<WorkspaceChangesData, { kind: 'ready' }>} ReadyChanges */

const tick = () => new Promise((resolve) => setImmediate(resolve))
function fixture(reads = new WorkspaceChangeReads()) {
  const requests = []
  const clock = { now: 0, focus: () => {}, deadlines: [] }
  const source = new RealWorkspaceChanges(
    (id, countsOnly) => new Promise((resolve, reject) => requests.push({ id, countsOnly, resolve, reject })),
    {
      reads,
      now: () => clock.now,
      onFocus: (listener) => {
        clock.focus = listener
        return () => {
          clock.focus = () => {}
        }
      },
      delay: (callback, ms) => {
        const deadline = { callback, ms, cancelled: false }
        clock.deadlines.push(deadline)
        return () => {
          deadline.cancelled = true
        }
      }
    }
  )
  /** @type {(epoch?: string, sessions?: WirePart<SessionSummary>[]) => void} */
  const snapshot = (
    epoch = 'e1',
    sessions = [
      { id: 'a', workspace: '/a' },
      { id: 'b', workspace: '/b' },
      { id: 'c', workspace: '/c' }
    ]
  ) => source.snapshot(partialWire({ epoch, sessions }))
  snapshot()
  return { source, requests, snapshot, clock }
}
/** @type {(id: string, name?: string, epoch?: string, workspace?: string) => WorkspaceChangesSnapshot} */
const reply = (id, name = 'current', epoch = 'e1', workspace = `/${id}`) =>
  partialWire({
    epoch,
    sessionId: id,
    workspace,
    data: { kind: 'ready', truncated: false, files: [{ path: name, availability: 'ready' }] }
  })

const shown = (source) => /** @type {ReadyChanges} */ (source.read().snapshot?.data)?.files[0].path

test("a switch starts B's read while A's is pending and keeps each Session's result for a switch back", async () => {
  const { source, requests, clock } = fixture()
  source.open('a')
  await tick()
  source.open('b')
  await tick()
  assert.deepEqual(
    requests.map(({ id }) => id),
    ['a', 'b'],
    "B's read does not wait for A's"
  )
  assert.deepEqual(source.read(), { sessionId: 'b', pending: true })
  requests[1].resolve(reply('b', 'b-first'))
  await tick()
  assert.equal(shown(source), 'b-first')
  requests[0].resolve(reply('a', 'a-first'))
  await tick()
  assert.equal(source.read().sessionId, 'b', "A's late reply does not replace the shown Session")

  // Within the floor, switching back shows A's kept result as current, with no read.
  clock.now = 5_000
  source.open('a')
  await tick()
  assert.equal(requests.length, 2)
  assert.equal(source.read().pending, false)
  assert.equal(shown(source), 'a-first')

  // Past it, B's kept result shows while it is revalidated, never a blank Loading.
  clock.now = 11_000
  source.open('b')
  await tick()
  assert.equal(requests.length, 3)
  assert.equal(source.read().pending, true)
  assert.equal(shown(source), 'b-first')
  requests[2].resolve(reply('b', 'b-second'))
  await tick()
  assert.equal(shown(source), 'b-second')
})

test('Changes panes share two read slots, skip closed panes and keep their own results', async () => {
  const reads = new WorkspaceChangeReads()
  const a = fixture(reads)
  const b = fixture(reads)
  const closed = fixture(reads)
  const c = fixture(reads)
  a.source.open('a')
  b.source.open('b')
  closed.source.open('c')
  c.source.open('c')
  await tick()
  assert.equal(closed.requests.length, 0)
  assert.equal(c.requests.length, 0)
  closed.source.close()
  b.requests[0].resolve(reply('b', 'second'))
  await tick()
  assert.equal(closed.requests.length, 0)
  assert.equal(c.requests[0].id, 'c')
  c.requests[0].resolve(reply('c', 'third'))
  a.requests[0].resolve(reply('a', 'first'))
  await tick()
  assert.deepEqual([shown(a.source), shown(b.source), shown(c.source)], ['first', 'second', 'third'])
})

test('reads across Sessions are limited, and a superseded queued Session never starts', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  source.open('b')
  await tick()
  source.open('c')
  await tick()
  assert.equal(requests.length, 2, 'two reads at most run at once')
  source.open('b')
  requests[0].resolve(reply('a'))
  await tick()
  assert.equal(requests.length, 2, 'C is no longer shown, so its queued read does not start')
  source.open('c')
  await tick()
  assert.deepEqual(
    requests.map(({ id }) => id),
    ['a', 'b', 'c']
  )
})

test("a Session's binding change discards its own late reply but not another Session's", async () => {
  const { source, requests, snapshot } = fixture()
  source.open('a')
  await tick()
  source.open('b')
  await tick()
  snapshot('e1', [
    { id: 'a', workspace: '/a' },
    { id: 'b', workspace: '/b-moved' }
  ])
  await tick()
  requests[1].resolve(reply('b', 'old-folder'))
  await tick()
  assert.equal(source.read().snapshot, undefined, "B's reply from the old folder is fenced")
  assert.equal(requests.length, 3)
  assert.equal(requests[2].id, 'b')
  requests[0].resolve(reply('a', 'a-result'))
  requests[2].resolve(reply('b', 'new-folder', 'e1', '/b-moved'))
  await tick()
  assert.equal(shown(source), 'new-folder')
  source.open('a')
  assert.equal(shown(source), 'a-result')
})

test('settlement and repeated refresh during a read coalesce without publishing its older result', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  source.event(partialWire({ update: { kind: 'turnChanged', turn: { sessionId: 'a', status: 'completed' } } }))
  source.refresh()
  source.refresh()
  requests[0].resolve(reply('a', 'before-settlement'))
  await tick()
  assert.equal(requests.length, 2)
  assert.equal(source.read().pending, true)
  assert.equal(source.read().snapshot, undefined)
  requests[1].resolve(reply('a', 'after-settlement'))
  await tick()
  assert.equal(/** @type {ReadyChanges} */ (source.read().snapshot.data).files[0].path, 'after-settlement')
  source.event(partialWire({ update: { kind: 'turnChanged', turn: { sessionId: 'b', status: 'completed' } } }))
  source.event(partialWire({ update: { kind: 'turnChanged', turn: { sessionId: 'a', status: 'working' } } }))
  await tick()
  assert.equal(requests.length, 2)
})

test('settled work in an overlapping workspace refreshes the selected Changes, including its counts', async () => {
  const { source, requests, snapshot } = fixture()
  snapshot('e1', [
    { id: 'a', workspace: '/work' },
    { id: 'shared', workspace: '/work' },
    { id: 'nested', workspace: '/work/src' },
    { id: 'separate', workspace: '/workshop' }
  ])
  source.open('a')
  await tick()
  requests[0].resolve(reply('a', 'initial', 'e1', '/work'))
  await tick()

  const settle = (id) =>
    source.event(
      partialWire({
        update: { kind: 'turnChanged', sessionId: id, turn: { sessionId: id, status: 'completed' } }
      })
    )
  settle('separate')
  await tick()
  assert.equal(requests.length, 1)
  settle('shared')
  await tick()
  assert.equal(requests.length, 2)
  assert.deepEqual([requests[1].id, requests[1].countsOnly], ['a', true])
  requests[1].resolve(reply('a', 'shared-change', 'e1', '/work'))
  await tick()
  source.open('a', true)
  await tick()
  settle('nested')
  requests[2].resolve(reply('a', 'out-of-date', 'e1', '/work'))
  await tick()
  assert.equal(requests.length, 4)
  assert.deepEqual([requests[3].id, requests[3].countsOnly], ['a', false])
  const latest = reply('a', 'nested-change', 'e1', '/work')
  requests[3].resolve(latest)
  await tick()
  assert.equal(source.read().snapshot, latest)
})

test('a republished change measurement does not rescan Git for a Turn already settled', async () => {
  const { source, requests } = fixture()
  const publish = (position, measured = false) => {
    const turn = turnOverview('a', `turn-${position}`, position, 'completed')
    if (measured) turn.changes = { status: 'measured', fileCount: 1, additions: 1, deletions: 0 }
    source.event({ sequence: 1, update: { kind: 'turnChanged', sessionId: 'a', turn } })
  }
  source.open('a', true)
  await tick()
  requests[0].resolve(reply('a'))
  await tick()
  for (const position of [0, 1]) {
    publish(position)
    await tick()
    requests.at(-1).resolve(reply('a'))
    await tick()
  }
  publish(0, true)
  publish(1, true)
  await tick()
  assert.equal(requests.length, 3, 'one initial read and one per settled Turn')
  assert.equal(source.read().pending, false)
})

test('returning to Changes from the tools list refreshes the same workspace once', async () => {
  const { source, requests } = fixture()
  source.open('a', true)
  await tick()
  requests[0].resolve(reply('a', 'first'))
  await tick()

  source.open('a', false)
  await tick()
  assert.equal(requests.length, 1, 'the tools list can show the current summary')
  source.open('a', true)
  source.open('a', true)
  await tick()
  assert.deepEqual(
    requests.map(({ id }) => id),
    ['a', 'a']
  )
  assert.equal(source.read().pending, true)
  assert.equal(/** @type {ReadyChanges} */ (source.read().snapshot.data).files[0].path, 'first')
  requests[1].resolve(reply('a', 'edited while in tools'))
  await tick()
  assert.equal(/** @type {ReadyChanges} */ (source.read().snapshot.data).files[0].path, 'edited while in tools')
})

test('opening Changes while the tools list is loading waits for a full read', async () => {
  const { source, requests } = fixture()
  source.open('a', false)
  await tick()
  source.open('a', true)
  requests[0].resolve(reply('a', 'counts-only'))
  await tick()
  assert.deepEqual(
    requests.map(({ countsOnly }) => countsOnly),
    [true, false]
  )
  assert.equal(source.read().pending, true)
  assert.equal(source.read().snapshot, undefined)
  requests[1].resolve(reply('a', 'detail'))
  await tick()
  assert.equal(source.read().pending, false)
  assert.equal(source.read().countsOnly, false)
  assert.equal(/** @type {ReadyChanges} */ (source.read().snapshot.data).files[0].path, 'detail')
})

test('a clean counts read in flight supplies the full panel, but re-entering still refreshes', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  source.open('a', true)
  const clean = reply('a')
  clean.data = { kind: 'ready', files: [], truncated: false }
  requests[0].resolve(clean)
  await tick()
  assert.equal(requests.length, 1)
  assert.equal(source.read().pending, false)
  assert.equal(source.read().countsOnly, false)
  assert.equal(source.read().snapshot, clean)

  source.open('a', false)
  source.open('a', true)
  await tick()
  assert.deepEqual(
    requests.map(({ countsOnly }) => countsOnly),
    [true, false]
  )
})

test('opening Changes after a completed counts read requests current details', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  const counts = reply('a', 'before a workspace edit')
  requests[0].resolve(counts)
  await tick()
  assert.equal(source.read().snapshot, counts)
  assert.equal(source.read().countsOnly, true)

  source.open('a', true)
  await tick()
  assert.equal(requests[1].countsOnly, false)
  assert.equal(source.read().countsOnly, true, 'the retained snapshot is counts-only until details settle')
  requests[1].resolve(reply('a', 'after the edit'))
  await tick()
  assert.equal(source.read().countsOnly, false)
  assert.equal(/** @type {ReadyChanges} */ (source.read().snapshot.data).files[0].path, 'after the edit')
})

test('briefly opening Changes then returning to tools uses the counts read already in flight', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  source.open('a', true)
  source.open('a', false)
  const counts = reply('a')
  requests[0].resolve(counts)
  await tick()
  assert.equal(requests.length, 1)
  assert.equal(source.read().pending, false)
  assert.equal(source.read().snapshot, counts)
  assert.equal(source.read().countsOnly, true)
})

test('an in-flight detail read serves both views', async () => {
  const { source, requests } = fixture()
  source.open('a', true)
  await tick()
  source.open('a', false)
  source.open('a', true)
  requests[0].resolve(reply('a'))
  await tick()
  assert.deepEqual(
    requests.map(({ countsOnly }) => countsOnly),
    [false]
  )
  assert.equal(source.read().pending, false)
  assert.equal(source.read().countsOnly, false)
})

test('a refresh keeps the displayed snapshot only while waiting for its outcome', async () => {
  const { source, requests } = fixture()
  source.open('a', true)
  await tick()
  const first = reply('a')
  requests[0].resolve(first)
  await tick()
  source.refresh()
  await tick()
  assert.equal(source.read().pending, true)
  assert.equal(source.read().snapshot, first)
  requests[1].reject(new Error('Git is unavailable'))
  await tick()
  assert.equal(source.read().error, 'Git is unavailable')
  assert.equal(source.read().snapshot, undefined)
})

test('error stays distinct from clean and manual retry recovers', async () => {
  const { source, requests } = fixture()
  source.open('a')
  await tick()
  requests[0].reject(new Error('Git is unavailable'))
  await tick()
  assert.equal(source.read().error, 'Git is unavailable')
  assert.equal(source.read().snapshot, undefined)
  source.refresh()
  await tick()
  requests[1].resolve({ ...reply('a'), data: { kind: 'ready', files: [], truncated: false } })
  await tick()
  assert.equal(source.read().error, undefined)
  assert.deepEqual(/** @type {ReadyChanges} */ (source.read().snapshot.data).files, [])
})

test('resync epoch, workspace change and deletion invalidate pending results', async () => {
  const { source, requests, snapshot } = fixture()
  source.open('a')
  await tick()
  source.resync()
  requests[0].resolve(reply('a', 'old-epoch'))
  await tick()
  assert.equal(source.read().snapshot, undefined)
  snapshot('e2')
  await tick()
  requests[1].resolve(reply('a', 'new-epoch', 'e2'))
  await tick()
  assert.equal(source.read().snapshot.epoch, 'e2')
  snapshot('e2', [{ id: 'a', workspace: '/moved' }])
  assert.equal(source.read().snapshot, undefined)
  await tick()
  requests[2].resolve(reply('a', 'wrong-binding', 'e2'))
  await tick()
  assert.match(source.read().error, /Workspace changed/)
  source.refresh()
  await tick()
  snapshot('e2', [])
  source.event(partialWire({ update: { kind: 'sessionRemoved', sessionId: 'a' } }))
  requests[3].resolve(reply('a', 'deleted', 'e2', '/moved'))
  await tick()
  assert.equal(source.read().sessionId, undefined)
  assert.equal(source.read().snapshot, undefined)
})

test('closing the panel or lifetime discards delayed responses and releases cached bodies', async () => {
  const { source, requests } = fixture()
  let emissions = 0
  source.subscribe(() => emissions++)
  source.open('a')
  await tick()
  source.open()
  const closedCount = emissions
  requests[0].resolve(reply('a', 'closed-panel'))
  await tick()
  assert.equal(emissions, closedCount)
  assert.equal(source.read().snapshot, undefined)
  source.open('a')
  await tick()
  source.close()
  const disposedCount = emissions
  requests[1].resolve(reply('a', 'disposed'))
  await tick()
  assert.equal(emissions, disposedCount)
  assert.equal(source.read().snapshot, undefined)
})

test('window focus revalidates a result older than ten seconds, once', async () => {
  const { source, requests, clock } = fixture()
  source.open('a', true)
  await tick()
  requests[0].resolve(reply('a'))
  await tick()
  clock.now = 9_999
  clock.focus()
  await tick()
  assert.equal(requests.length, 1, 'a read within the floor is current')
  clock.now = 10_000
  clock.focus()
  clock.focus()
  await tick()
  assert.equal(requests.length, 2)
  assert.equal(requests[1].countsOnly, false)
  assert.equal(source.read().pending, true)
  assert.equal(shown(source), 'current', 'the result stays visible while it is revalidated')
  requests[1].resolve(reply('a'))
  await tick()
  clock.now = 15_000
  clock.focus()
  source.open()
  clock.now = 60_000
  clock.focus()
  await tick()
  assert.equal(requests.length, 2, 'focus reads nothing within the floor or with no reader')
})

test('a lost reply ends at the deadline with an error, and Retry reads again', async () => {
  const { source, requests, clock } = fixture()
  source.open('a', true)
  await tick()
  assert.equal(clock.deadlines[0].ms, 17_000)
  clock.deadlines[0].callback()
  await tick()
  assert.equal(source.read().pending, false)
  assert.equal(source.read().error, 'Reading Changes took too long.')
  source.refresh()
  await tick()
  assert.equal(requests.length, 2)
  requests[0].resolve(reply('a', 'late'))
  requests[1].resolve(reply('a', 'retried'))
  await tick()
  assert.equal(shown(source), 'retried')
  assert.equal(clock.deadlines[1].cancelled, true)
})

test('a Session outside the active list, such as an archived one, still reads its Changes', async () => {
  const { source, requests } = fixture()
  source.open('archived', true)
  await tick()
  assert.equal(requests[0]?.id, 'archived')
  requests[0].resolve(reply('archived', 'archived-change'))
  await tick()
  assert.equal(source.read().sessionId, 'archived')
  assert.equal(shown(source), 'archived-change')
})

test('after a reconnect or a workspace move, the new read starts without waiting for the old one', async () => {
  // Gemini review (2026-12-05): the superseded read kept the Session marked as reading, so the
  // replacement waited for it, up to the 17-second deadline, behind "Loading changes".
  const { source, requests, snapshot } = fixture()
  source.open('a')
  await tick()
  source.resync()
  snapshot('e2')
  await tick()
  assert.equal(requests.length, 2, 'the new connection reads at once')
  requests[1].resolve(reply('a', 'new-epoch', 'e2'))
  await tick()
  assert.equal(shown(source), 'new-epoch')
  requests[0].resolve(reply('a', 'old-epoch'))
  await tick()
  assert.equal(shown(source), 'new-epoch', 'the late old reply changes nothing')

  source.refresh()
  await tick()
  snapshot('e2', [{ id: 'a', workspace: '/moved' }])
  await tick()
  assert.equal(requests.length, 4, 'a moved workspace reads at once too')
  requests[3].resolve(reply('a', 'moved', 'e2', '/moved'))
  await tick()
  assert.equal(shown(source), 'moved')
  requests[2].resolve(reply('a', 'before-move', 'e2'))
  await tick()
  assert.equal(shown(source), 'moved')
})

test('the Changes shortcut only promises a lower bound when the workspace scan stopped early', () => {
  const snapshot = reply('a')
  const data = /** @type {ReadyChanges} */ (snapshot.data)
  data.truncated = true
  const state = { pending: false, snapshot }
  assert.equal(changesOpenItem(state).summary, 'At least 1 file')
  assert.equal(changesOpenItem(state).counts, undefined)
  data.truncated = false
  assert.equal(changesOpenItem(state).summary, '1 file')
})
