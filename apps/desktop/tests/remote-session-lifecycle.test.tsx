import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import type {
  Command,
  CommandReceipt,
  RemoteAgentCall,
  RemoteAgentReply,
  SessionSummary,
  Snapshot
} from '../src/generated/contracts'
import { createArchivedSessions } from '../src/remote-source/archived-sessions'
import type { Request } from '../src/remote-source/history-reader'
import type { RemotePeer } from '../src/remote-source/peer'
import {
  createRemoteSessionLifecycle,
  sessionCommandAction,
  SESSION_TITLE_LIMIT
} from '../src/remote-source/session-lifecycle'

function receipt(intentId: string, sessionId: string, patch: Partial<CommandReceipt> = {}): CommandReceipt {
  return {
    commandId: intentId,
    projectId: null,
    sessionId,
    turnId: null,
    accepted: true,
    error: null,
    ...patch
  }
}

function sessionActionOf(call: RemoteAgentCall) {
  assert.equal(call.kind, 'sessionAction')
  if (call.kind !== 'sessionAction') throw new Error('Expected a Session action')
  return call
}

function fixture(options: {
  scopes?: RemotePeer['scopes']
  online?: boolean
  supported?: boolean
  intent?: () => string
  reply?: (call: Extract<RemoteAgentCall, { kind: 'sessionAction' }>) => RemoteAgentReply
}) {
  const calls: RemoteAgentCall[] = []
  const peer: RemotePeer = {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: '1',
    online: options.online ?? true,
    scopes: options.scopes ?? ['read', 'operate'],
    io: async () => assert.fail('Unexpected file access'),
    async agent(call) {
      calls.push(call)
      if (call.kind !== 'sessionAction') return assert.fail('Unexpected agent call')
      return (
        options.reply?.(call) ?? {
          kind: 'sessionAction',
          receipt: receipt(call.intentId, call.sessionId)
        }
      )
    }
  }
  const request = (async (call: RemoteAgentCall, kind: RemoteAgentReply['kind']) => {
    const reply = await peer.agent(call)
    assert.equal(reply.kind, kind)
    return reply
  }) as unknown as Request
  const lifecycle = createRemoteSessionLifecycle({
    peer: () => peer,
    request,
    supported: () => options.supported ?? true,
    intent: options.intent
  })
  return { peer, calls, request, lifecycle }
}

test('session menu commands become explicit bound Session actions', async () => {
  const { calls, lifecycle } = fixture({})
  const rename: Command = {
    kind: 'renameSession',
    commandId: 'rename-1',
    sessionId: 'session',
    title: 'Renamed'
  }
  const pin: Command = {
    kind: 'pinSession',
    commandId: 'pin-1',
    sessionId: 'session',
    pinned: true
  }
  const unread: Command = {
    kind: 'markSession',
    commandId: 'unread-1',
    sessionId: 'session',
    unread: true
  }
  const interrupt: Command = {
    kind: 'interrupt',
    commandId: 'stop-1',
    sessionId: 'session',
    turnId: 'turn'
  }
  assert.deepEqual(sessionCommandAction(rename)?.action, { kind: 'rename', title: 'Renamed' })
  assert.equal(sessionCommandAction(interrupt), undefined)
  assert.equal(await lifecycle.submit(interrupt), undefined)
  assert.deepEqual(calls, [])

  const renamed = await lifecycle.submit(rename)
  assert.equal(renamed?.accepted, true)
  assert.equal(renamed?.commandId, 'rename-1')
  assert.equal((await lifecycle.submit(pin))?.accepted, true)
  assert.equal((await lifecycle.submit(unread))?.accepted, true)
  assert.deepEqual(
    calls.map((call) => sessionActionOf(call)),
    [
      {
        kind: 'sessionAction',
        sessionId: 'session',
        intentId: 'rename-1',
        action: { kind: 'rename', title: 'Renamed' }
      },
      {
        kind: 'sessionAction',
        sessionId: 'session',
        intentId: 'pin-1',
        action: { kind: 'pin', pinned: true }
      },
      {
        kind: 'sessionAction',
        sessionId: 'session',
        intentId: 'unread-1',
        action: { kind: 'markUnread', unread: true }
      }
    ]
  )

  // Archived rows stay read-only for these menu commands before any call.
  const archived = await lifecycle.submit(pin, { archived: true })
  assert.equal(archived?.accepted, false)
  assert.equal(archived?.error, 'Archived sessions are read-only.')
  assert.equal(calls.length, 3)

  // Oversized titles are refused locally; a retry with the same intent is
  // sent again so the host receipt can answer it without repeating the write.
  const longTitle = 'x'.repeat(SESSION_TITLE_LIMIT + 1)
  const long = await lifecycle.submit({ ...rename, commandId: 'long-1', title: longTitle })
  assert.equal(long?.accepted, false)
  assert.equal(calls.length, 3)
  const boundary = await lifecycle.submit({
    ...rename,
    commandId: 'edge-1',
    title: 'x'.repeat(SESSION_TITLE_LIMIT)
  })
  assert.equal(boundary?.accepted, true)
  assert.equal(calls.length, 4)
  const first = sessionActionOf(calls[3]!)
  assert.equal(first.intentId, 'edge-1')
  await lifecycle.send('session', 'edge-1', { kind: 'rename', title: 'x'.repeat(SESSION_TITLE_LIMIT) })
  assert.equal(calls.length, 5)
  assert.deepEqual(calls[4], calls[3])
})

test('offline, read-only and older hosts refuse Session actions without contacting the host', async () => {
  const cases: Array<[Parameters<typeof fixture>[0], string]> = [
    [{ online: false }, 'Wait for this computer to reconnect.'],
    [{ scopes: ['read'] }, 'This connection does not have permission for this action.'],
    [{ supported: false }, 'Update ByteBite Code on the host computer to manage sessions.']
  ]
  for (const [options, expected] of cases) {
    const { calls, lifecycle } = fixture(options)
    assert.equal(lifecycle.available(), false)
    const result = await lifecycle.submit({
      kind: 'pinSession',
      commandId: 'pin-1',
      sessionId: 'session',
      pinned: true
    })
    assert.equal(result?.accepted, false)
    assert.equal(result?.error, expected)
    assert.equal(result?.commandId, 'pin-1')
    assert.deepEqual(calls, [])
  }
})

test('host receipts are matched to the intent and exact Session', async () => {
  const wrongIntent = fixture({
    reply: (call) => ({
      kind: 'sessionAction',
      receipt: receipt('other', call.sessionId)
    })
  })
  await assert.rejects(wrongIntent.lifecycle.archive('session'), /The host returned a different receipt\./)
  const wrongSession = fixture({
    reply: (call) => ({
      kind: 'sessionAction',
      receipt: receipt(call.intentId, 'other')
    })
  })
  await assert.rejects(wrongSession.lifecycle.restore('session'), /The host returned a different receipt\./)
  const refused = fixture({
    reply: (call) => ({
      kind: 'sessionAction',
      receipt: receipt(call.intentId, call.sessionId, {
        accepted: false,
        error: 'This session has a working turn. Stop it or wait for it to finish, then archive.',
        archiveBlocker: undefined
      })
    })
  })
  const result = await refused.lifecycle.archive('session')
  assert.equal(result.accepted, false)
  assert.match(result.error ?? '', /working turn/)
})

test('archived list restore reports state and keeps legacy read-only compatibility', async () => {
  const pending: ((value: RemoteAgentReply) => void)[] = []
  const calls: RemoteAgentCall[] = []
  let autoRestore: CommandReceipt | undefined
  const snapshot = {
    epoch: 'host',
    projects: [{ id: 'project', name: 'Project' }],
    sessions: [{ id: 'active' }]
  } as Snapshot
  const archivedRow = (id: string) =>
    ({
      id,
      title: id,
      projectId: 'project',
      workspace: 'Work',
      providerConversationReference: null,
      archive: { archivedAtMs: 1, reason: 'manual' }
    }) as SessionSummary
  const peer: RemotePeer = {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: '1',
    online: true,
    scopes: ['read', 'operate'],
    io: async () => assert.fail('Unexpected file access'),
    agent(call) {
      calls.push(call)
      if (call.kind === 'overview' && call.archived) return new Promise((resolve) => pending.push(resolve))
      if (call.kind === 'sessionAction')
        return Promise.resolve({
          kind: 'sessionAction',
          receipt: autoRestore ?? receipt(call.intentId, call.sessionId)
        })
      return assert.fail('Unexpected agent call')
    }
  }
  const request = (async (call: RemoteAgentCall, kind: RemoteAgentReply['kind']) => {
    const reply = await peer.agent(call)
    assert.equal(reply.kind, kind)
    return reply
  }) as unknown as Request
  let next = 0
  const lifecycle = createRemoteSessionLifecycle({
    peer: () => peer,
    request,
    intent: () => `intent-${++next}`
  })

  const legacy = createArchivedSessions(peer)
  assert.equal(legacy.sessionArchive, undefined)
  assert.equal('restore' in legacy.source, false)
  assert.equal('archive' in legacy.source, false)
  legacy.close()

  const archive = createArchivedSessions(peer, lifecycle)
  const source = archive.sessionArchive
  assert.ok(source)
  assert.equal('restore' in source, true)
  assert.equal(source.readArchived(), archive.source.readArchived())
  archive.snapshot(snapshot)
  archive.source.openArchived()
  const reply = pending.shift()
  assert.ok(reply)
  reply({
    kind: 'overview',
    epoch: 'host',
    sequence: 1,
    projects: [],
    sessions: [archivedRow('old')],
    nextOffset: null
  })
  await setImmediate()
  assert.deepEqual(
    archive.source.readArchived().sessions.map((row) => row.sessionId),
    ['old']
  )

  autoRestore = receipt('intent-1', 'old', {
    accepted: false,
    error: 'The host refused the restore.'
  })
  const refused = await source.restore('old')
  assert.equal(refused.accepted, false)
  assert.equal(sessionActionOf(calls.at(-1)!).action.kind, 'restore')
  assert.equal(archive.source.readArchived().restoreErrors.old, 'The host refused the restore.')
  assert.equal(archive.source.readArchived().restoring.size, 0)
  assert.equal(archive.source.readArchived().sessions.length, 1)

  autoRestore = undefined
  const restored = await source.restore('old')
  assert.equal(restored.accepted, true)
  assert.deepEqual(archive.source.readArchived().sessions, [])
  assert.equal(archive.source.readArchived().restoreErrors.old, undefined)
  assert.equal(sessionActionOf(calls.at(-1)!).intentId, 'intent-2')

  // The archive action path uses the same bound Session action.
  assert.equal((await source.archive('active')).accepted, true)
  assert.deepEqual(sessionActionOf(calls.at(-1)!), {
    kind: 'sessionAction',
    sessionId: 'active',
    intentId: 'intent-3',
    action: { kind: 'archive' }
  })
  archive.close()
})
