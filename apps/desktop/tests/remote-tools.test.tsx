import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { CHUNK, decode } from '../src/lib/remote-transfer-binary'
import { Transfer, type Progress } from '../src/components/remote-tools/transfer'
import { showFileTab } from '../src/components/side-panel/side-panels'
import type { RemoteIoCall, Snapshot, WorkspaceFileChange } from '../src/generated/contracts'
import type { RemotePeer } from '../src/remote-source/peer'
import { createRemoteTools } from '../src/remote-source/workspace-tools'

const sessionId = 'session'
const path = 'src/file.txt'
const snapshot = {
  epoch: 'epoch',
  sequence: 1,
  sessions: [{ id: sessionId, workspace: 'Code', latestTurnStatus: 'completed' }]
} as Snapshot
const peer: RemotePeer = {
  accountId: 'account',
  hostId: 'host',
  deviceId: 'device',
  grantId: 'grant',
  label: 'Host',
  online: true,
  scopes: ['read'],
  cursor: '1',
  agent: async () => assert.fail('Unexpected agent call'),
  io: async () => assert.fail('Unexpected file operation')
}

function fileHost(bytes: Buffer, calls: RemoteIoCall[]): RemotePeer {
  return {
    ...peer,
    scopes: ['read', 'fileRead'],
    async io(call) {
      calls.push(call)
      switch (call.kind) {
        case 'fileList':
          return {
            kind: 'directory',
            items: [{ name: call.path ? 'file.txt' : 'src', directory: !call.path, size: 0 }],
            next: null
          }
        case 'downloadStart':
          return {
            kind: 'transfer',
            transferId: 'read',
            path: call.path,
            offset: 0,
            size: bytes.length,
            sha256: createHash('sha256').update(bytes).digest('hex')
          }
        case 'downloadChunk': {
          const part = bytes.subarray(call.offset, call.offset + CHUNK)
          return {
            kind: 'chunk',
            offset: call.offset,
            nextOffset: call.offset + part.length,
            data: part.toString('base64')
          }
        }
        case 'transferCancel':
          return { kind: 'ok' }
        default:
          return assert.fail('Unexpected IO')
      }
    }
  }
}

test('remote Files keeps tabs per pane, lists relative paths and releases verified UTF-8 previews', async (t) => {
  const calls: RemoteIoCall[] = []
  const value = 'a'.repeat(CHUNK - 1) + 'ışık'
  const host = fileHost(Buffer.from(value), calls)
  const pane = createRemoteTools(host)
  const other = createRemoteTools(host)
  t.after(() => other.close())
  pane.snapshot(snapshot)
  other.snapshot(snapshot)
  const files = pane.workspaceFiles!
  files.setVisible({ kind: 'files', sessionId })
  await setImmediate()
  files.toggleFolder(sessionId, 'src')
  await setImmediate()
  assert.equal(files.tree(sessionId).folders.get('src')?.page?.entries[0]?.path, path)
  pane.sidePanels.save(showFileTab({}, sessionId, { path }))
  assert.deepEqual(other.sidePanels.read(), {})
  const loaded = new Promise<void>((resolve) => {
    const stop = files.subscribe(() => {
      if (files.file(sessionId, path)?.pending === false) {
        stop()
        resolve()
      }
    })
  })
  files.setVisible({ kind: 'file', sessionId, path })
  await loaded
  const content = files.file(sessionId, path)?.result?.content
  assert.equal(content?.kind, 'textComplete')
  assert.equal(content.text, value)
  assert.equal(calls.at(-1)?.kind, 'transferCancel')
  assert.equal(other.workspaceFiles?.file(sessionId, path), undefined)
  pane.close()
  assert.equal(files.file(sessionId, path), undefined)
  assert.deepEqual(pane.sidePanels.read(), {})
})

test('remote preview limits bytes, excludes split UTF-8 and prevents parent traversal', async (t) => {
  const calls: RemoteIoCall[] = []
  const prefix = 'a'.repeat(2 * CHUNK - 1)
  const pane = createRemoteTools(fileHost(Buffer.from(prefix + '界'), calls))
  t.after(() => pane.close())
  pane.snapshot(snapshot)
  const files = pane.workspaceFiles!
  files.setVisible({ kind: 'file', sessionId, path: '../secret' })
  await setImmediate()
  assert.equal(calls.length, 0)
  files.setVisible({ kind: 'file', sessionId, path })
  await setImmediate()
  const content = files.file(sessionId, path)?.result?.content
  assert.equal(content?.kind, 'textWindow')
  assert.equal(content.text, prefix)
  assert.deepEqual(
    calls.map((call) => call.kind),
    ['downloadStart', 'downloadChunk', 'downloadChunk', 'transferCancel']
  )
})

test('remote Changes fetches a single bounded diff and discards late responses after close', async () => {
  const calls: string[] = []
  const pane = createRemoteTools({
    ...peer,
    async agent(call) {
      calls.push(call.kind)
      return {
        kind: 'workspace',
        revision: 'v1',
        data: {
          kind: 'ready',
          truncated: false,
          files: Array.from({ length: 100 }, (_, i): WorkspaceFileChange => ({
            path: String(i),
            layer: 'unstaged',
            change: 'modified',
            additions: 1,
            deletions: 0,
            availability: 'ready',
            patch: call.kind === 'diff' ? '+new' : null,
            message: null
          }))
        }
      }
    }
  })
  assert.equal(pane.workspaceFiles, undefined)
  pane.snapshot(snapshot)
  const changes = pane.workspaceChanges
  changes.open(sessionId)
  await setImmediate()
  changes.open(sessionId, true)
  await setImmediate()
  const data = changes.read().snapshot?.data
  assert.equal(data?.kind, 'ready')
  assert.equal(data.files[99]?.patch, '+new')
  assert.deepEqual(calls, ['workspace', 'diff'])
  changes.refresh()
  await Promise.resolve()
  pane.close()
  await setImmediate()
  assert.equal(changes.read().snapshot, undefined)
})

test('search uses the host index and rejects a result from before reconnect', async (t) => {
  const host: RemotePeer = {
    ...peer,
    async agent(call) {
      if (call.kind !== 'search') return assert.fail('Unexpected request')
      return {
        kind: 'search',
        results: {
          epoch: 'epoch',
          sequence: 1,
          query: call.query.query,
          sessions: [{ sessionId, title: 'Host result', titleMatches: [], recentAtMs: 1 }],
          messages: []
        }
      }
    }
  }
  const pane = createRemoteTools(host)
  t.after(() => pane.close())
  pane.snapshot(snapshot)
  const input = { query: 'Host', activeSessionId: null, pickedSessionId: null }
  assert.equal((await pane.sessionSearch.search(input)).sessions[0]?.title, 'Host result')
  const late = pane.sessionSearch.search(input)
  pane.updatePeer({ ...host, online: false })
  pane.updatePeer(host)
  await assert.rejects(late, /connection changed/)
})

test('large uploads adapt to acknowledgements, pause with one outstanding block and probe again on resume', async (t) => {
  let now = 0
  t.mock.method(performance, 'now', () => now)
  const delays = [100, 100, 100, 100, 100, 601, 600, 400, 399, 601, 601, 100, 100]
  for (const size of [2 * 1024 * 1024, 1024 * 1024, 1024 * 1024 - 1]) {
    const bytes = new Uint8Array(size)
    for (let i = 0; i < size; i++) bytes[i] = i % 251
    const file = new File([bytes], 'upload.bin')
    const sha256 = createHash('sha256').update(bytes).digest('hex')
    const info = { kind: 'transfer' as const, path, transferId: 'upload', offset: 0, size, sha256 }
    let inFlight = false
    let commits = 0
    const lengths: number[] = []
    const host: RemotePeer = {
      ...peer,
      scopes: ['read', 'fileWrite'],
      async io(call) {
        assert.equal(inFlight, false)
        switch (call.kind) {
          case 'fileInspect':
            return { kind: 'file', version: null, size: 0 }
          case 'uploadStart':
            assert.equal(call.sha256, sha256)
            return { ...info }
          case 'transferStatus':
            return { ...info }
          case 'uploadChunk': {
            inFlight = true
            await setImmediate()
            assert.equal(call.offset, info.offset)
            const block = decode(call.data, 192 * 1024)
            assert.deepEqual(block, bytes.subarray(info.offset, info.offset + block.length))
            info.offset += block.length
            now += delays[lengths.length] ?? 100
            lengths.push(block.length)
            inFlight = false
            return { ...info }
          }
          case 'uploadCommit':
            assert.equal(info.offset, size)
            commits++
            return { kind: 'ok' }
          default:
            return assert.fail('Unexpected transfer operation')
        }
      }
    }
    let previous: Progress | undefined
    const run = (pauseAt?: number) => {
      const abort = new AbortController()
      const transfer = new Transfer(
        { peer: host, sessionId },
        abort.signal,
        (progress) => {
          previous = progress
          if (lengths.length === pauseAt) abort.abort()
        },
        () => {},
        async () => false
      )
      return transfer.upload(file, path, previous)
    }
    if (size === 2 * 1024 * 1024) {
      await assert.rejects(run(delays.length), { name: 'AbortError' })
      assert.equal(commits, 0)
      assert.deepEqual(
        lengths.map((n) => n / CHUNK),
        [1, 1, 2, 3, 4, 4, 2, 2, 2, 3, 1, 1, 2]
      )
    }
    assert.deepEqual(await run(), { path })
    assert.equal(commits, 1)
    if (size < 1024 * 1024) {
      assert.ok(lengths.every((n) => n <= CHUNK))
    } else {
      const start = size === 1024 * 1024 ? 0 : delays.length
      assert.deepEqual(lengths.slice(start, start + 4), [CHUNK, CHUNK, 2 * CHUNK, 3 * CHUNK])
    }
  }
})
