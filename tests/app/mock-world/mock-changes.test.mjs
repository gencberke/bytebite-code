import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockChanges } from '../../../apps/desktop/src/mock/mock-changes.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { ChangeFile, SessionChanges } from '../../../apps/desktop/src/app-source/changes-source.ts' */
/** @import { Session } from '../../../apps/desktop/src/generated/contracts.ts' */

function fixture(projectId = 'project') {
  const clock = new MockClock()
  /** @type {Session} */
  const session = partialWire({ id: 's', projectId, turns: [] })
  const source = new MockChanges({ clock, sessions: new Map([['s', session]]) })
  const start = (id) => {
    session.turns.push(partialWire({ id, status: 'working' }))
    source.started('s', id)
  }
  const settle = (id) => {
    session.turns.find((turn) => turn.id === id).status = 'completed'
    source.settled('s', id)
  }
  // The tests read `files` only once a scope is ready; on any other state the assertion fails.
  const state = () => /** @type {SessionChanges & { data: { files: ChangeFile[] } }} */ (source.read().sessions.s)
  return { clock, session, source, start, settle, state }
}

test('aggregate and per-turn scopes agree while retaining distinct files and counts', () => {
  const { source, start, settle, state } = fixture()
  start('one')
  assert.equal(state().data.kind, 'loading')
  settle('one')
  start('two')
  settle('two')
  const all = state().data.files
  assert.equal(all.length, 2)
  source.selectScope('s', 'one')
  const first = state().data.files
  source.selectScope('s', 'two')
  const second = state().data.files
  assert.deepEqual(all, [...first, ...second])
  assert.notEqual(first[0].path, second[0].path)
  assert.notEqual(first[0].additions, second[0].additions)
})

test('initialization starts a new boundary without reconstructing earlier turns', () => {
  const { clock, source, start, settle, state } = fixture(null)
  start('old')
  settle('old')
  assert.equal(state().data.kind, 'no-git')
  assert.equal(source.initializeGit('s'), true)
  clock.advance(500)
  assert.equal(state().baselinePosition, 1)
  source.selectScope('s', 'old')
  assert.equal(state().data.kind, 'error')
  start('new')
  settle('new')
  source.selectScope('s', 'all')
  assert.deepEqual(
    state().turns.map((turn) => turn.status),
    ['untracked', 'ready']
  )
  assert.equal(state().data.files.length, 1)
})

test('failure stays visible until retry recovers, including after scope changes', () => {
  const { clock, source, start, settle, state } = fixture()
  source.setProfile('s', 'failure')
  start('one')
  settle('one')
  assert.equal(state().data.kind, 'error')
  assert.equal(source.retry('s'), true)
  assert.equal(state().data.kind, 'loading')
  source.selectScope('s', 'one')
  clock.advance(500)
  assert.equal(state().data.kind, 'ready')
  assert.equal(state().data.files.length, 1)
})

test('large file loads are fenced on scope change and close', () => {
  const { clock, source, start, settle, state } = fixture()
  source.setProfile('s', 'large')
  start('one')
  settle('one')
  const path = state().data.files.find((file) => file.availability === 'large').path
  assert.equal(source.loadLargeFile('s', path), true)
  source.selectScope('s', 'one')
  clock.advance(500)
  assert.equal(state().data.files.find((file) => file.path === path).availability, 'large')
  source.loadLargeFile('s', path)
  source.close()
  const snapshot = structuredClone(source.read())
  clock.advance(500)
  assert.deepEqual(source.read(), snapshot)
})

test('diagnostic profiles replace tracked saved snapshots without recovering untracked history', () => {
  const { clock, source, start, settle, state } = fixture()
  start('saved')
  settle('saved')
  source.setProfile('s', 'large')
  const path = state().data.files.find((file) => file.availability === 'large').path
  source.loadLargeFile('s', path)
  source.setProfile('s', 'binary')
  clock.advance(500)
  assert.equal(
    state().data.files.some((file) => file.availability === 'binary'),
    true
  )
  assert.equal(
    state().data.files.some((file) => file.path === path),
    false
  )
  source.setProfile('s', 'empty')
  assert.deepEqual(state().data.files, [])
  source.setProfile('s', 'failure')
  assert.equal(state().data.kind, 'error')
  source.setProfile('s', 'ready')
  assert.equal(state().data.kind, 'ready')
  assert.equal(state().data.files.length, 1)
  source.setProfile('s', 'no-git')
  source.setProfile('s', 'ready')
  assert.equal(state().data.kind, 'no-git')
  source.initializeGit('s')
  clock.advance(500)
  assert.equal(state().baselinePosition, 1)
  assert.equal(state().turns[0].status, 'untracked')
  assert.deepEqual(state().data.files, [])
})

test('a failure preset applies when saved history is first read', () => {
  const clock = new MockClock()
  /** @type {Map<string, Session>} */
  const sessions = new Map([
    ['s', partialWire({ id: 's', projectId: 'project', turns: [{ id: 'saved', status: 'completed' }] })]
  ])
  const source = new MockChanges({ clock, sessions })
  source.setProfile('s', 'failure')
  source.selectScope('s', 'all')
  assert.equal(source.read().sessions.s.data.kind, 'error')
})

test('loading a large patch makes all advertised additions and deletions inspectable', () => {
  const { clock, source, start, settle, state } = fixture()
  source.setProfile('s', 'large')
  start('one')
  settle('one')
  const original = state().data.files.find((file) => file.availability === 'large')
  source.loadLargeFile('s', original.path)
  clock.advance(500)
  const loaded = state().data.files.find((file) => file.path === original.path)
  assert.equal(loaded.availability, 'ready')
  const lines = loaded.hunks.flat()
  assert.equal(lines.filter((line) => line.kind === 'added').length, original.additions)
  assert.equal(lines.filter((line) => line.kind === 'removed').length, original.deletions)
  assert.equal(lines.filter((line) => line.kind === 'added').at(-1).newNumber, original.additions)
  assert.equal(lines.filter((line) => line.kind === 'removed').at(-1).oldNumber, original.deletions)
})
