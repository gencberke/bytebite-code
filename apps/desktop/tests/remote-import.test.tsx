import assert from 'node:assert/strict'
import test from 'node:test'
import type { RemoteAgentCall, SessionSummary, Snapshot } from '../src/generated/contracts'
import type { RemotePeer } from '../src/remote-source/peer'
import { createRemoteSessionSource } from '../src/remote-source/session-source'

const project = { id: 'project', name: 'Project', root: 'Code', position: 0, pinned: false }
const model = { provider: 'Codex', model: 'Model', effort: null }
const existing: SessionSummary = {
  id: 'existing',
  title: 'Current session',
  workspace: project.root,
  provider: model.provider,
  providerInstance: model.provider,
  projectId: project.id,
  providerConversationReference: null,
  pinned: false,
  unread: false,
  createdAtMs: 1,
  lastActivityAtMs: 2,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: model,
  nextWorkModes: null,
  queue: { entries: [], paused: false, pauseReason: null },
  pendingRequests: 0,
  pendingQuestions: 0
}

async function setup(t: test.TestContext, scopes: RemotePeer['scopes'] = ['read', 'operate', 'import']) {
  const calls: RemoteAgentCall[] = []
  const stamp = { epoch: 'host', sequence: 1 }
  let snapshot: Snapshot | undefined
  let imported = false
  const peer: RemotePeer = {
    accountId: 'account',
    deviceId: 'device',
    hostId: 'host',
    label: 'Host',
    grantId: 'grant',
    cursor: 'initial',
    online: true,
    scopes,
    io: async () => assert.fail('Import must not use remote file access'),
    async agent(call) {
      calls.push(call)
      switch (call.kind) {
        case 'overview':
          return {
            kind: 'overview',
            ...stamp,
            projects: [project],
            sessions: [existing, { ...existing, id: 'another' }, ...(imported ? [{ ...existing, id: 'new' }] : [])],
            nextOffset: null
          }
        case 'sessionView':
          return {
            kind: 'sessionView',
            revision: 'reviewed-' + call.sessionId,
            activity: 'activity',
            template: { folder: project.root, provider: model.provider, model: model.model, mode: 'Default' },
            control: {
              ...stamp,
              sessionId: call.sessionId,
              summary: { ...existing, id: call.sessionId },
              runtimePresent: false,
              latestTurn: null,
              pendingRequests: []
            }
          }
        case 'importPreview':
          return {
            kind: 'importPreview',
            sessions: {
              partial: false,
              skipped: 0,
              duplicates: 0,
              entries: [
                {
                  conversationId: 'source',
                  revision: 'source',
                  title: 'Imported conversation',
                  modifiedMs: 1,
                  messages: 1,
                  omitted: 0,
                  resumable: true
                }
              ]
            }
          }
        case 'importSession':
          imported = true
          stamp.sequence++
          return { kind: 'imported', sessionId: 'new' }
        default:
          throw new Error('Unexpected host call')
      }
    }
  }
  const source = createRemoteSessionSource(peer)
  t.after(() => source.close())
  await new Promise<void>((resolve, reject) => {
    source.connect({
      snapshot(value) {
        snapshot = value
        resolve()
      },
      error: reject,
      resync() {},
      event() {}
    })
  })
  assert.equal(source.externalSessions, undefined)
  await source.prepareStart(existing.id)
  return { peer, source, calls, listed: (id: string) => snapshot?.sessions.some((row) => row.id === id) }
}

test('import requires a reviewed row and publishes the new session before returning its ID', async (t) => {
  const { source, calls, listed } = await setup(t)
  const external = source.externalSessions!
  const preview = await external.preview(project.id, model.provider)
  const revision = preview.entries[0]!.revision
  await assert.rejects(external.importSession(project.id, model.provider, 'unseen'))
  await assert.rejects(external.importSession('other', model.provider, revision))
  await assert.rejects(external.importSession(project.id, 'Claude', revision))
  const session = await external.importSession(project.id, model.provider, revision)
  assert.equal(session, 'new')
  assert.ok(listed(session))
  await assert.rejects(external.importSession(project.id, model.provider, revision))
  assert.deepEqual(
    calls.filter((call) => call.kind === 'importSession'),
    [{ kind: 'importSession', sessionId: existing.id, revision: 'reviewed-existing', sourceRevision: 'source' }]
  )
})

test('a new template, disconnection or a closed pane invalidates the reviewed import', async (t) => {
  const { source, peer, calls } = await setup(t)
  const external = source.externalSessions!
  const preview = () => external.preview(project.id, model.provider)
  const submit = () => external.importSession(project.id, model.provider, 'source')
  const pending = preview()
  source.clearStart()
  await assert.rejects(pending)
  await source.prepareStart(existing.id)
  await preview()
  await source.prepareStart('another')
  await assert.rejects(submit())
  await preview()
  source.updatePeer({ ...peer, online: false })
  source.updatePeer(peer)
  await assert.rejects(submit())
  await preview()
  source.close()
  await assert.rejects(submit())
  assert.ok(!calls.some((call) => call.kind === 'importSession'))
})

test('ordinary send permission does not grant access to external conversations', async (t) => {
  const { source } = await setup(t, ['read', 'operate'])
  assert.equal(source.externalSessions, undefined)
})
