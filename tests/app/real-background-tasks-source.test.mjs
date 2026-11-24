import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { RealBackgroundTasks } from '../../apps/desktop/src/real-source/background-tasks-source.ts'
import { partialWire } from './wire-fixture.ts'

/** @import { BackgroundTask, BackgroundTaskState } from '../../apps/desktop/src/generated/contracts.ts' */
/** @type {(id?: string, extra?: Partial<BackgroundTask>) => BackgroundTask} */
const task = (id = 'job', extra = {}) => ({
  id,
  kind: 'command',
  label: id,
  itemId: null,
  turnId: null,
  startedAtMs: 1,
  state: { kind: 'running' },
  outputRevision: 'old',
  outputWhileRunning: true,
  ...extra
})
/** @type {BackgroundTaskState} */
const ended = { kind: 'ended', reason: 'exited', exitCode: 0, atMs: 3 }

function fixture() {
  const headers = []
  const tails = []
  const commands = []
  const source = new RealBackgroundTasks(
    (sessionId, lookup) => new Promise((resolve, reject) => headers.push({ sessionId, lookup, resolve, reject })),
    (sessionId, taskId) => new Promise((resolve, reject) => tails.push({ sessionId, taskId, resolve, reject })),
    async (command) => {
      commands.push(command)
      return partialWire({ commandId: command.commandId, accepted: true })
    }
  )
  const snapshot = (epoch = 'e1') =>
    source.snapshot(partialWire({ epoch, sequence: 10, backgroundTaskSessions: ['a'] }))
  snapshot()
  /** @type {(sequence: number, task: BackgroundTask, sessionId?: string) => void} */
  const change = (sequence, task, sessionId = 'a') =>
    source.event({ sequence, update: { kind: 'backgroundTaskChanged', sessionId, task } })
  /** @type {(sequence: number, tasks: BackgroundTask[], epoch?: string) => void} */
  const reply = (sequence, tasks, epoch = 'e1') => {
    const read = headers.shift()
    read.resolve({ sequence, epoch, sessionId: read.sessionId, tasks })
  }
  return { source, headers, tails, commands, snapshot, change, reply }
}

test('sidebar flags publish on membership changes and removal', () => {
  const { source } = fixture()
  const updates = []
  source.subscribe(() => updates.push([...source.backgroundTaskSessions()]))
  assert.deepEqual([...source.backgroundTaskSessions()], ['a'])
  source.event({
    sequence: 11,
    update: { kind: 'sessionControlChanged', sessionId: 'b', runtimePresent: true, hasBackgroundTasks: true }
  })
  source.event({
    sequence: 12,
    update: { kind: 'sessionControlChanged', sessionId: 'b', runtimePresent: false, hasBackgroundTasks: true }
  })
  source.event({
    sequence: 13,
    update: { kind: 'sessionControlChanged', sessionId: 'a', runtimePresent: false, hasBackgroundTasks: false }
  })
  source.event({ sequence: 14, update: { kind: 'sessionRemoved', sessionId: 'b' } })
  assert.deepEqual(updates, [['a', 'b'], ['b'], []])
  source.close()
})

test('roster shows unlinked jobs and delayed roster and historical reads preserve newer headers', async () => {
  const { source, change, headers, reply } = fixture()
  source.select('a')
  assert.equal(source.readSession('a').loading, true)
  await setImmediate()
  assert.equal(headers[0].lookup, undefined)
  change(11, task())
  assert.deepEqual(source.readSession('a').tasks, [task()])
  change(12, task('job', { itemId: 'item', turnId: 'turn' }))
  reply(10, [task(), task('recent', { state: ended })])
  await setImmediate()
  assert.deepEqual(source.readSession('a'), {
    loading: false,
    tasks: [task('job', { itemId: 'item', turnId: 'turn' }), task('recent', { state: ended })]
  })
  const itemRead = source.ensureForItem('a', 'older-item')
  assert.equal(source.ensureForItem('a', 'older-item'), itemRead)
  const taskRead = source.ensureForTask('a', 'older-task')
  assert.equal(source.ensureForTask('a', 'older-task'), taskRead)
  await setImmediate()
  assert.deepEqual(
    headers.map(({ lookup }) => lookup),
    [{ itemId: 'older-item' }, { taskId: 'older-task' }]
  )
  change(13, task('older-task', { state: ended, outputRevision: 'current' }))
  reply(12, [task('by-item', { itemId: 'older-item', state: ended })])
  reply(12, [task('older-task', { state: ended })])
  await Promise.all([itemRead, taskRead])
  assert.deepEqual(
    source.readSession('a').tasks.map(({ id, outputRevision }) => [id, outputRevision]),
    [
      ['job', 'old'],
      ['recent', 'old'],
      ['older-task', 'current'],
      ['by-item', 'old']
    ]
  )
  source.close()
})

test('watched output polls at one second, refreshes on revisions and end, and ignores retired reads', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const { source, change, reply, tails } = fixture()
  source.select('a')
  await setImmediate()
  reply(10, [task()])
  await setImmediate()
  const stop = source.watchOutput('a', 'job')
  const stopSecond = source.watchOutput('a', 'job')
  t.after(() => source.close())
  assert.equal(source.readOutput('a', 'job').loading, true)
  await setImmediate()
  assert.equal(tails.length, 1)
  const output = (revision, tail = revision) => ({ revision, droppedBytes: '90071992547409930', tail })
  tails.shift().resolve(output('old'))
  await setImmediate()
  assert.deepEqual(source.readOutput('a', 'job'), { ...output('old'), loading: false, error: undefined })
  stopSecond()
  t.mock.timers.tick(999)
  await setImmediate()
  assert.equal(tails.length, 0)
  t.mock.timers.tick(1)
  await setImmediate()
  assert.equal(tails.length, 1)
  change(11, task('job', { outputRevision: 'next' }))
  tails.shift().resolve(output('old', 'stale'))
  await setImmediate()
  assert.equal(tails.length, 1, 'revision changed during the poll')
  assert.equal(source.readOutput('a', 'job').tail, 'old')
  tails.shift().resolve(output('next'))
  await setImmediate()
  change(12, task('job', { outputRevision: 'next', state: ended }))
  await setImmediate()
  assert.equal(tails.length, 1, 'end requests a final read even if the revision is unchanged')
  tails.shift().resolve(output('final'))
  await setImmediate()
  t.mock.timers.tick(2000)
  await setImmediate()
  assert.equal(tails.length, 0)
  assert.equal(source.readOutput('a', 'job').tail, 'final')

  change(13, task('job', { outputRevision: 'late', state: ended }))
  const stopOther = source.watchOutput('b', 'job')
  await setImmediate()
  assert.deepEqual(
    tails.map(({ sessionId, taskId }) => [sessionId, taskId]),
    [
      ['a', 'job'],
      ['b', 'job']
    ]
  )
  stop()
  tails.shift().resolve(output('retired'))
  tails.shift().resolve(output('other'))
  await setImmediate()
  assert.equal(source.readOutput('a', 'job').tail, '')
  assert.equal(source.readOutput('b', 'job').tail, 'other')
  change(14, task('job', { outputRevision: 'resync' }), 'b')
  await setImmediate()
  source.resync()
  assert.deepEqual([...source.backgroundTaskSessions()], [])
  tails.shift().resolve(output('retired epoch'))
  await setImmediate()
  assert.equal(source.readOutput('b', 'job').tail, '')
  stopOther()
})

test('a fresh snapshot reloads a selected roster and close fences pending reads', async () => {
  const { source, commands, headers, snapshot, reply } = fixture()
  assert.equal((await source.stopTask('a', 'job', 'one')).accepted, true)
  assert.equal((await source.stopAllTasks('a', 'all')).accepted, true)
  assert.deepEqual(commands, [
    { kind: 'stopBackgroundTask', sessionId: 'a', taskId: 'job', commandId: 'one' },
    { kind: 'stopAllBackgroundTasks', sessionId: 'a', commandId: 'all' }
  ])
  source.select('a')
  await setImmediate()
  source.resync()
  snapshot('e2')
  await setImmediate()
  assert.equal(headers.length, 2)
  reply(100, [task('old epoch')])
  await setImmediate()
  assert.deepEqual(source.readSession('a'), { tasks: [], loading: true })
  reply(10, [task('current')], 'e2')
  await setImmediate()
  assert.equal(source.readSession('a').tasks[0].id, 'current')
  source.select('a')
  await setImmediate()
  source.close()
  reply(11, [task('after close')], 'e2')
  await setImmediate()
  assert.deepEqual(source.readSession('a'), { tasks: [], loading: false })
})

test('real Session connection publishes the live sidebar set and sends scoped host lookups', async () => {
  const { ScriptedEngine, openRealController } = await import('./scripted-engine-connection.ts')
  const engine = new ScriptedEngine(
    partialWire({
      epoch: 'e1',
      sequence: 10,
      sessions: [],
      backgroundTaskSessions: ['old'],
      projects: [],
      providerProfiles: [],
      providerChecks: [],
      restartContinuations: [],
      usageLimits: []
    })
  )
  const calls = []
  const controller = await openRealController({
    set channel(listener) {
      engine.channel = listener
    },
    invoke(name, args) {
      if (name === 'read_background_tasks') {
        calls.push(args)
        return Promise.resolve({ epoch: 'e1', sequence: 10, sessionId: args.sessionId, tasks: [] })
      }
      return engine.invoke(name, args)
    }
  })
  try {
    const { source, controller: session } = controller
    const backgrounds = source.backgroundTasks
    await backgrounds.ensureForItem('old', 'item')
    await backgrounds.ensureForTask('old', 'task')
    assert.deepEqual(calls, [
      { sessionId: 'old', itemId: 'item' },
      { sessionId: 'old', taskId: 'task' }
    ])
    const snapshots = []
    session.subscribe(() => snapshots.push(session.read().snapshot.backgroundTaskSessions))
    engine.channel({
      kind: 'update',
      event: {
        sequence: 11,
        update: { kind: 'sessionControlChanged', sessionId: 'new', runtimePresent: true, hasBackgroundTasks: true }
      }
    })
    engine.channel({
      kind: 'update',
      event: {
        sequence: 12,
        update: { kind: 'sessionControlChanged', sessionId: 'new', runtimePresent: true, hasBackgroundTasks: true }
      }
    })
    engine.channel({
      kind: 'update',
      event: {
        sequence: 13,
        update: { kind: 'sessionControlChanged', sessionId: 'old', runtimePresent: false, hasBackgroundTasks: false }
      }
    })
    assert.deepEqual(snapshots, [['old', 'new'], ['new']])
    assert.deepEqual([...backgrounds.backgroundTaskSessions()], ['new'])
    engine.channel({ kind: 'update', event: { sequence: 14, update: { kind: 'sessionRemoved', sessionId: 'new' } } })
    assert.deepEqual(session.read().snapshot.backgroundTaskSessions, [])
    assert.deepEqual([...backgrounds.backgroundTaskSessions()], [])
  } finally {
    controller.close()
  }
})

test('a poll at the same revision keeps the output snapshot and sends no notification', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const { source, reply, tails } = fixture()
  t.after(() => source.close())
  source.select('a')
  await setImmediate()
  reply(10, [task()])
  await setImmediate()
  source.watchOutput('a', 'job')
  await setImmediate()
  const payload = { revision: 'old', droppedBytes: '0', tail: 'latest output' }
  tails.shift().resolve(payload)
  await setImmediate()
  const previous = source.readOutput('a', 'job')
  let notifications = 0
  source.subscribe(() => notifications++)
  t.mock.timers.tick(1000)
  await setImmediate()
  assert.equal(tails.length, 1)
  tails.shift().resolve(payload)
  await setImmediate()
  assert.equal(source.readOutput('a', 'job'), previous)
  assert.equal(notifications, 0)
})

test('Retry recovers a failed ended-task read while its output is watched', async (t) => {
  const { source, reply, tails } = fixture()
  t.after(() => source.close())
  source.select('a')
  await setImmediate()
  reply(10, [task('job', { state: ended })])
  await setImmediate()
  const release = source.watchOutput('a', 'job')
  await setImmediate()
  tails.shift().reject(new Error('Read interrupted'))
  await setImmediate()
  assert.equal(source.readOutput('a', 'job').error, 'Read interrupted')

  source.retryOutput('a', 'job')
  source.retryOutput('a', 'job')
  await setImmediate()
  assert.equal(tails.length, 1)
  assert.equal(source.readOutput('a', 'job').loading, true)
  tails.shift().resolve({ tail: 'final output', revision: 'final', droppedBytes: '0' })
  await setImmediate()
  assert.equal(source.readOutput('a', 'job').tail, 'final output')
  assert.equal(source.readOutput('a', 'job').error, undefined)

  release()
  source.retryOutput('a', 'job')
  await setImmediate()
  assert.equal(tails.length, 0)
})
