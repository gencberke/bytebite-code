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

test('roster shows unlinked jobs and delayed roster and historical reads preserve newer headers', async () => {
  const { source, change, headers, reply } = fixture()
  source.watchSession('a')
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
  source.watchSession('a')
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
  const previous = source.readOutput('a', 'job')
  let notifications = 0
  const unsubscribe = source.subscribe(() => notifications++)
  tails.shift().resolve(output('old'))
  await setImmediate()
  assert.equal(source.readOutput('a', 'job'), previous)
  assert.equal(notifications, 0, 'an unchanged poll does not wake subscribers')
  unsubscribe()
  t.mock.timers.tick(1000)
  await setImmediate()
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
  assert.deepEqual([...source.backgroundTaskSessions().keys()], [])
  tails.shift().resolve(output('retired epoch'))
  await setImmediate()
  assert.equal(source.readOutput('b', 'job').tail, '')
  stopOther()
})

test('an unopened Session separates its preview from a running agent and follows their exits', async () => {
  const { source, change, reply } = fixture()
  await setImmediate()
  reply(10, [task('server', { kind: 'command', label: 'serve' }), task('child', { kind: 'agent' })])
  await setImmediate()
  const activity = () => source.backgroundTaskSessions().get('a')
  assert.deepEqual(activity(), { hasAgent: true, hasCommand: true })
  change(11, task('child', { kind: 'agent', state: ended }))
  assert.deepEqual(activity(), { hasAgent: false, hasCommand: true })
  change(12, task('server', { state: ended }))
  assert.equal(activity(), undefined)
})

test('a fresh snapshot reloads a selected roster and close fences pending reads', async () => {
  const { source, commands, headers, snapshot, reply } = fixture()
  assert.equal((await source.stopTask('a', 'job', 'one')).accepted, true)
  assert.equal((await source.stopAllTasks('a', 'all')).accepted, true)
  assert.deepEqual(commands, [
    { kind: 'stopBackgroundTask', sessionId: 'a', taskId: 'job', commandId: 'one' },
    { kind: 'stopAllBackgroundTasks', sessionId: 'a', commandId: 'all' }
  ])
  source.watchSession('a')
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
  source.watchSession('a')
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
        return Promise.resolve({ epoch: 'e1', sequence: 10, sessionId: args.sessionId, tasks: [task()] })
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
      { sessionId: 'old' },
      { sessionId: 'old', itemId: 'item' },
      { sessionId: 'old', taskId: 'task' }
    ])
    const updates = []
    assert.deepEqual([...backgrounds.backgroundTaskSessions().keys()], ['old'])
    backgrounds.subscribe(() => updates.push([...backgrounds.backgroundTaskSessions().keys()]))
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
        update: { kind: 'sessionControlChanged', sessionId: 'new', runtimePresent: false, hasBackgroundTasks: true }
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
    assert.deepEqual([...backgrounds.backgroundTaskSessions().keys()], ['new'])
    engine.channel({ kind: 'update', event: { sequence: 14, update: { kind: 'sessionRemoved', sessionId: 'new' } } })
    assert.deepEqual(session.read().snapshot.backgroundTaskSessions, [])
    assert.deepEqual([...backgrounds.backgroundTaskSessions().keys()], [])
    assert.deepEqual(updates, [['old', 'new'], ['new'], []])
  } finally {
    controller.close()
  }
})

test('Retry recovers a failed ended-task read while its output is watched', async (t) => {
  const { source, reply, tails } = fixture()
  t.after(() => source.close())
  source.watchSession('a')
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

test('an unopened session drops speculative activity on failure and retires its headers on archive', async () => {
  const { source, headers, change } = fixture()
  await setImmediate()
  headers.shift().reject(new Error('Unavailable'))
  await setImmediate()
  assert.equal(source.backgroundTaskSessions().has('a'), false)
  change(11, task())
  assert.deepEqual(source.backgroundTaskSessions().get('a'), { hasAgent: false, hasCommand: true })
  source.event({ sequence: 12, update: { kind: 'sessionArchived', sessionId: 'a' } })
  change(13, task())
  assert.equal(source.backgroundTaskSessions().has('a'), false)
  assert.deepEqual(source.readSession('a').tasks, [])
  source.close()
})

test('a reconnect bounds speculative reads, reloads each open Session once and ignores retired work', async () => {
  const { source, headers } = fixture()
  const live = Array.from({ length: 100 }, (_, index) => 'job-' + index)
  source.resync()
  const stop = source.watchSession('gone')
  stop()
  source.watchSession('reading')
  source.watchSession('reading')
  source.snapshot(partialWire({ epoch: 'e2', sequence: 20, backgroundTaskSessions: live }))
  await setImmediate()
  assert.deepEqual(
    headers.map((h) => h.sessionId),
    ['reading', ...live.slice(0, 4)]
  )
  assert.equal(source.backgroundTaskSessions().size, 100)
  source.watchSession(live[5])
  await setImmediate()
  assert.equal(headers.at(-1).sessionId, live[5], 'selection bypasses waiting background work')
  source.event({ sequence: 21, update: { kind: 'sessionArchived', sessionId: live[4] } })
  source.event({
    sequence: 22,
    update: { kind: 'sessionControlChanged', sessionId: live[6], runtimePresent: true, hasBackgroundTasks: false }
  })
  headers[1].resolve({ epoch: 'e2', sequence: 20, sessionId: live[0], tasks: [task()] })
  await setImmediate()
  assert.equal(headers.at(-1).sessionId, live[7])
  source.close()
  for (const read of headers) read.resolve({ epoch: 'e2', sequence: 21, sessionId: read.sessionId, tasks: [] })
  await setImmediate()
  assert.equal(headers.length, 7, 'closing stops the remaining lookups')
})

test('a new pane reuses live task headers and shares one output watch with its window', async () => {
  const { ScriptedEngine, openRealController } = await import('./scripted-engine-connection.ts')
  const engine = new ScriptedEngine({ backgroundTaskSessions: ['live'] })
  const calls = []
  const window = await openRealController({
    set channel(listener) {
      engine.channel = listener
    },
    invoke(name, args) {
      if (name === 'read_background_tasks') {
        calls.push('headers')
        return Promise.resolve({ epoch: engine.snapshot.epoch, sequence: 1, sessionId: 'live', tasks: [task()] })
      }
      if (name === 'read_background_task_output') {
        calls.push('output')
        return Promise.resolve({ revision: 'old', tail: 'running', droppedBytes: '0' })
      }
      return engine.invoke(name, args)
    }
  })
  try {
    await setImmediate()
    const pane = window.source.createPane()
    const connection = pane.connect({ snapshot() {}, event() {}, resync() {}, error: assert.fail })
    const first = window.source.backgroundTasks
    const second = pane.backgroundTasks
    const a = first.watchOutput('live', 'job')
    const b = second.watchOutput('live', 'job')
    await setImmediate()
    assert.deepEqual(calls, ['headers', 'output'])
    assert.equal(second.readOutput('live', 'job').tail, 'running')
    b()
    connection.close()
    assert.equal(first.readOutput('live', 'job').tail, 'running')
    a()
    assert.equal(first.readOutput('live', 'job').tail, '')
  } finally {
    window.close()
  }
})

test('a new connection does not wait for blocked reads in the previous one', async () => {
  const { source, headers } = fixture()
  source.snapshot(partialWire({ epoch: 'old', sequence: 1, backgroundTaskSessions: ['a', 'b', 'c', 'd', 'e'] }))
  await setImmediate()
  source.resync()
  source.snapshot(partialWire({ epoch: 'next', sequence: 1, backgroundTaskSessions: ['current'] }))
  await setImmediate()
  assert.deepEqual(
    headers.map(({ sessionId }) => sessionId),
    ['a', 'b', 'c', 'd', 'current']
  )
  source.close()
  for (const read of headers) read.resolve({ epoch: 'old', sequence: 1, sessionId: read.sessionId, tasks: [] })
  await setImmediate()
  assert.equal(headers.length, 5)
})
