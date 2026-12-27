import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import type { RemoteAgentReply, SessionSummary, Snapshot } from '../src/generated/contracts'
import { createArchivedSessions } from '../src/remote-source/archived-sessions'
import { remoteCommands } from '../src/remote-source/remote-commands'
import type { Reply } from '../src/remote-source/history-reader'
import type { RemotePeer } from '../src/remote-source/peer'

function fixture() {
  const pending: ((value: RemoteAgentReply) => void)[] = []
  const offsets: number[] = []
  const peer: RemotePeer = {
    accountId: 'account',
    deviceId: 'device',
    grantId: 'grant',
    hostId: 'host',
    label: 'Host',
    scopes: ['read'],
    cursor: '1',
    online: true,
    io: async () => assert.fail('Unexpected file access'),
    agent(call) {
      assert.equal(call.kind, 'overview')
      assert.equal(call.archived, true)
      offsets.push(call.offset)
      return new Promise((resolve) => pending.push(resolve))
    }
  }
  const archive = createArchivedSessions(peer)
  const snapshot = {
    epoch: 'host',
    projects: [{ id: 'p', name: 'Project' }],
    sessions: [{ id: 'active' }]
  } as Snapshot
  archive.snapshot(snapshot)
  async function reply(ids: string[], nextOffset: number | null = null, epoch = 'host') {
    const resolve = pending.shift()
    assert.ok(resolve)
    resolve({
      kind: 'overview',
      epoch,
      sequence: 1,
      projects: [],
      nextOffset,
      sessions: ids.map(
        (id) =>
          ({
            id,
            title: id,
            projectId: 'p',
            workspace: 'Work',
            providerConversationReference: null,
            archive: id === 'active' ? undefined : { archivedAtMs: 1, reason: 'manual' }
          }) as SessionSummary
      )
    })
    await setImmediate()
  }
  return { archive, source: archive.source, peer, snapshot, offsets, reply }
}

test('remote archive reads only while expanded and retries a refused page without losing earlier rows', async () => {
  const { archive, source, peer, offsets, reply } = fixture()
  archive.updatePeer({ ...peer, cursor: '2' })
  assert.deepEqual(offsets, [])
  assert.equal(source.readArchived().status, 'closed')
  assert.equal('restore' in source, false)
  assert.equal('archive' in source, false)
  source.openArchived()
  await reply(['first'], 32)
  assert.equal(source.readArchived().sessions[0]?.projectName, 'Project')
  source.loadMoreArchived()
  source.loadMoreArchived()
  await reply(['active'])
  assert.ok(source.readArchived().error)
  assert.deepEqual(
    source.readArchived().sessions.map((s) => s.sessionId),
    ['first']
  )
  source.retryArchived()
  await reply(['first', 'second'])
  assert.deepEqual(
    source.readArchived().sessions.map((s) => s.sessionId),
    ['first', 'second']
  )
  assert.equal(source.readArchived().hasMore, false)
  source.closeArchived()
  archive.updatePeer({ ...peer, cursor: '3' })
  assert.deepEqual(offsets, [0, 32, 32])
  source.openArchived()
  await reply([])
  assert.equal(source.readArchived().status, 'ready')
  assert.deepEqual(source.readArchived().sessions, [])
  archive.close()
})

test('a transport break keeps archive pages, while losing read access clears them', async () => {
  const { archive, source, peer, offsets, reply } = fixture()
  source.openArchived()
  await reply(['first'], 32)
  source.loadMoreArchived()
  await reply(['second'], 64)
  source.loadMoreArchived()
  archive.updatePeer({ ...peer, online: false })
  const ids = () => source.readArchived().sessions.map((row) => row.sessionId)
  assert.deepEqual(ids(), ['first', 'second'])
  await reply(['stale'])
  archive.updatePeer(peer)
  assert.deepEqual(ids(), ['first', 'second'])
  assert.deepEqual(offsets, [0, 32, 64])
  source.loadMoreArchived()
  await reply(['third'])
  assert.deepEqual(ids(), ['first', 'second', 'third'])
  archive.updatePeer({ ...peer, scopes: [] })
  assert.deepEqual(ids(), [])
  archive.close()
})

test('closed readers, earlier cursors and replaced epochs cannot publish a stale archive', async () => {
  const { archive, source, peer, snapshot, offsets, reply } = fixture()
  source.openArchived()
  source.closeArchived()
  source.openArchived()
  archive.updatePeer({ ...peer, cursor: '2' })
  archive.snapshot({ ...snapshot, epoch: 'next' })
  for (const id of ['closed', 'old cursor', 'old epoch']) {
    await reply([id])
    assert.equal(source.readArchived().status, 'loading')
  }
  await reply(['wrong epoch'])
  assert.equal(source.readArchived().status, 'error')
  source.retryArchived()
  await reply(['current'], 32, 'next')
  archive.updatePeer({ ...peer, cursor: '3', change: { from: '2', sessionIds: ['active'] } })
  archive.snapshot({ ...snapshot, epoch: 'next', sessions: [...snapshot.sessions] })
  assert.deepEqual(offsets, [0, 0, 0, 0, 0])
  source.loadMoreArchived()
  archive.close()
  await reply(['late'], null, 'next')
  assert.equal(source.readArchived().status, 'closed')
  assert.deepEqual(source.readArchived().sessions, [])
})

test('operate permission cannot modify archived work but an earlier send can still recover its receipt', async () => {
  const { peer } = fixture()
  const view = {
    kind: 'sessionView',
    revision: '1',
    activity: '1',
    template: null,
    control: {
      epoch: 'host',
      sequence: 1,
      sessionId: 'old',
      runtimePresent: false,
      latestTurn: null,
      pendingRequests: [],
      summary: { id: 'old', archive: { archivedAtMs: 5, reason: 'manual' } } as SessionSummary
    }
  } satisfies Reply<'sessionView'>
  const calls: string[] = []
  const commands = remoteCommands(
    () => ({ ...peer, scopes: ['read', 'operate'] }),
    async <K extends RemoteAgentReply['kind']>(call: Parameters<RemotePeer['agent']>[0], kind: K) => {
      calls.push(call.kind)
      assert.equal(kind, 'receipt')
      assert.equal(call.kind, 'receipt')
      return {
        kind: 'receipt',
        intentId: call.intentId,
        status: 'admitted',
        sessionId: 'old',
        turnId: 'turn'
      } as Reply<K>
    },
    () => view,
    () => [],
    () => undefined,
    () => {}
  )
  const send = { kind: 'sendMessage', sessionId: 'old', text: 'message', commandId: commands.commandId() } as const
  assert.equal((await commands.submit(send)).accepted, false)
  assert.equal(
    (await commands.submit({ kind: 'interrupt', sessionId: 'old', turnId: 'turn', commandId: commands.commandId() }))
      .accepted,
    false
  )
  assert.deepEqual(calls, [])
  assert.equal((await commands.submit({ ...send, commandId: 'prior-attempt' })).accepted, true)
  assert.deepEqual(calls, ['receipt'])
})
