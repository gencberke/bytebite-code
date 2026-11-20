import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockWorkspaces } from '../../../apps/desktop/src/mock/mock-workspaces.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { Session } from '../../../apps/desktop/src/generated/contracts.ts' */

function fixture() {
  const clock = new MockClock()
  /** @type {Session} */
  const session = partialWire({
    id: 's',
    title: 'First message',
    workspace: '/mock/workspaces/s',
    projectId: null,
    provider: 'Codex',
    providerInstance: 'default',
    providerConversationReference: 'ref',
    createdAtMs: 1,
    lastActivityAtMs: 1,
    pinned: false,
    unread: false,
    turns: [],
    items: [{ id: 'history' }],
    requests: []
  })
  const sessions = new Map([[session.id, session]])
  const projects = new Map([
    ['ledger', { id: 'ledger', root: '/mock/ledger-api', name: 'Ledger', pinned: false, position: 0 }]
  ])
  let id = 0
  const changes = []
  const workspaces = new MockWorkspaces({
    clock,
    sessions,
    projects,
    id: () => `id-${++id}`,
    changed: (...args) => changes.push(args)
  })
  workspaces.started('s')
  return { clock, session, sessions, projects, workspaces, changes }
}

test('conflicts require a choice and move preserves Session identity and history', async () => {
  const { clock, session, workspaces, changes } = fixture()
  await workspaces.preview('s', { projectId: 'ledger' })
  assert.deepEqual(
    workspaces.read().move.files.map(({ path, conflict }) => [path, conflict]),
    [
      ['README.md', true],
      ['notes.txt', false]
    ]
  )
  await workspaces.confirm()
  assert.equal(workspaces.read().move.phase, 'preview')
  assert.match(workspaces.read().move.blockedReason, /conflict/i)
  workspaces.resolve('README.md', 'keep-destination')
  const before = structuredClone(session)
  await workspaces.confirm()
  workspaces.dismiss()
  assert.equal(workspaces.read().move.phase, 'moving')
  clock.advance(800)
  assert.equal(workspaces.read().move.phase, 'moved')
  assert.deepEqual(session, { ...before, workspace: '/mock/ledger-api', projectId: 'ledger' })
  assert.deepEqual(changes.at(-1), [['s'], ['ledger']])
})

test('busy or unsupported moves refuse mutation and completion rechecks destination', async () => {
  const { clock, session, sessions, workspaces } = fixture()
  session.turns.push(partialWire({ status: 'working' }))
  await workspaces.preview('s', { name: 'New Project' })
  await workspaces.confirm()
  assert.match(workspaces.read().move.blockedReason, /active work/i)
  session.turns = []
  workspaces.setProfile('continuation-unsupported')
  await workspaces.confirm()
  assert.match(workspaces.read().move.blockedReason, /continuation/i)
  workspaces.setProfile('ready')
  await workspaces.confirm()
  sessions.set('other', {
    ...session,
    id: 'other',
    workspace: '/mock/projects/new-project',
    turns: [partialWire({ status: 'working' })]
  })
  clock.advance(800)
  assert.equal(workspaces.read().move.phase, 'failed')
  assert.equal(session.workspace, '/mock/workspaces/s')
})

test('failure is retryable and manual rename fences a late title', async () => {
  const { clock, session, projects, workspaces } = fixture()
  session.title = 'My title'
  workspaces.manuallyRenamed('s')
  workspaces.setProfile('move-failure')
  await workspaces.preview('s', { name: 'Fresh Project' })
  await workspaces.confirm()
  clock.advance(1200)
  assert.equal(workspaces.read().move.phase, 'failed')
  assert.equal(session.title, 'My title')
  assert.equal(session.workspace, '/mock/workspaces/s')
  assert.equal(projects.size, 1)
  workspaces.setProfile('ready')
  await workspaces.confirm()
  clock.advance(800)
  assert.equal(workspaces.read().move.phase, 'moved')
  assert.equal(projects.get(session.projectId).name, 'Fresh Project')
})

test('availability publication reflects profile and current move phase', async () => {
  const clock = new MockClock()
  /** @type {Session} */
  const session = partialWire({
    id: 's',
    title: 'Review the project',
    workspace: '/mock/workspaces/s',
    projectId: null,
    turns: []
  })
  const sessions = new Map([['s', session]])
  const published = []
  let workspaces
  workspaces = new MockWorkspaces({
    clock,
    sessions,
    projects: new Map(),
    id: () => 'project',
    changed: () => published.push({ phase: workspaces.read().move?.phase, reason: workspaces.unavailableReason('s') })
  })
  workspaces.started('s')
  workspaces.setProfile('missing-folder')
  assert.match(published.at(-1).reason, /missing/)
  workspaces.setProfile('ready')
  assert.equal(published.at(-1).reason, undefined)
  await workspaces.preview('s', { name: 'Project' })
  await workspaces.confirm()
  assert.equal(published.at(-1).phase, 'moving')
  assert.match(published.at(-1).reason, /progress/)
  clock.advance(800)
  assert.equal(published.at(-1).phase, 'moved')
  assert.equal(published.at(-1).reason, undefined)
})
