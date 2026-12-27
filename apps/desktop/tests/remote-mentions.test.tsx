import assert from 'node:assert/strict'
import test from 'node:test'
import type { RemoteAgentCall, RemoteAgentReply, WorkspaceMentionIndex } from '../src/generated/contracts'
import type { Request } from '../src/remote-source/history-reader'
import type { RemotePeer } from '../src/remote-source/peer'
import { createRemoteMentions } from '../src/remote-source/workspace-mentions'

function peer(overrides: Partial<RemotePeer> = {}): RemotePeer {
  return {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    cursor: 'cursor',
    online: true,
    scopes: ['read', 'fileRead'],
    features: ['catalog', 'mentions'],
    agent: async () => assert.fail('Mentions must use the request helper'),
    io: async () => assert.fail('Mentions must not use file I/O'),
    ...overrides
  }
}

function setup(reply: (call: RemoteAgentCall) => Promise<RemoteAgentReply>) {
  const calls: RemoteAgentCall[] = []
  const request = (async (call: RemoteAgentCall, kind: RemoteAgentReply['kind']) => {
    calls.push(call)
    const result = await reply(call)
    if (result.kind !== kind) throw new Error('Unexpected response')
    return result
  }) as unknown as Request
  return { calls, request }
}

const index: WorkspaceMentionIndex = {
  files: ['src/lib.rs', 'README.md'],
  folders: ['src'],
  partial: false
}

test('remote mentions require FileRead and the negotiated mentions feature', async () => {
  const { calls, request } = setup(async () => ({ kind: 'mentions', index }))
  for (const value of [
    peer({ features: ['catalog'] }),
    peer({ features: undefined }),
    peer({ scopes: ['read'] }),
    peer({ online: false })
  ]) {
    const read = createRemoteMentions(() => value, request)
    assert.equal(await read('session', 'Code'), null)
  }
  assert.deepEqual(calls, [])

  const current = peer()
  const read = createRemoteMentions(() => current, request)
  assert.equal(await read(null, 'Code'), null)
  assert.deepEqual(calls, [])

  assert.deepEqual(await read('session', 'Folder label only'), index)
  assert.deepEqual(calls, [{ kind: 'mentions', sessionId: 'session' }])
})

test('remote mentions discard stale grants and unsafe paths', async () => {
  let current = peer()
  const stale = setup(async () => {
    current = peer({ grantId: 'replacement' })
    return { kind: 'mentions', index }
  })
  const readStale = createRemoteMentions(() => current, stale.request)
  assert.equal(await readStale('session', 'Code'), null)

  let changed = peer()
  const lost = setup(async () => {
    changed = peer({ features: ['catalog'] })
    return { kind: 'mentions', index }
  })
  assert.equal(await createRemoteMentions(() => changed, lost.request)('session', 'Code'), null)

  for (const path of [
    '/etc/passwd',
    '\\Windows\\win.ini',
    'C:\\Windows\\win.ini',
    'C:/Windows/win.ini',
    '../outside',
    'src/../../outside',
    '.git/config'
  ]) {
    const unsafe = setup(async () => ({ kind: 'mentions', index: { ...index, files: [path] } }))
    assert.equal(await createRemoteMentions(() => peer(), unsafe.request)('session', 'Code'), null)
  }
})
