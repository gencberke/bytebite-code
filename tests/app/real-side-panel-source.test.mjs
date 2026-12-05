import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'
import { partialWire } from './wire-fixture.ts'

const receipt = (command) => ({
  commandId: command.commandId,
  accepted: true,
  sessionId: null,
  turnId: null,
  projectId: null,
  error: null
})
const snapshot = (sequence, value) => ({
  sequence,
  settings: value === undefined ? [] : [{ key: 'sidePanels', value }]
})
let id = 0
const commandId = () => `command-${++id}`

/** The side panels view of a settings store, which owns the reads and events. */
function sidePanelSource(submit, read, commandId) {
  const store = new SettingsStore(submit, read, commandId)
  return Object.assign(store.sidePanels, { load: () => store.load(), event: (event) => store.event(event) })
}

/** @type {(open: boolean, kind: 'changes' | 'new') => import('../../apps/desktop/src/components/side-panel/side-panels.ts').SidePanel} */
const panel = (open, kind) => ({
  open,
  tabs: [kind === 'new' ? { id: 'new', kind: 'new' } : { id: 'changes', kind: 'changes' }],
  activeTabId: kind
})

test('a restart reopens each Session on the panel it left, dropping entries that do not decode', async () => {
  const stored = {
    a: { open: true, tool: 'changes' },
    b: { open: false, tool: 'unknown' },
    c: { open: 'yes' },
    d: 7,
    e: { open: true }
  }
  const source = sidePanelSource(
    async (command) => receipt(command),
    async () => snapshot(3, stored),
    commandId
  )
  await source.load()
  assert.deepEqual(source.read(), { a: panel(true, 'changes'), b: panel(false, 'new'), e: panel(true, 'new') })
})

test('a change shows at once, is saved under one key and survives the echo of an older save', async () => {
  const requests = []
  const source = sidePanelSource(
    (command) => new Promise((resolve) => requests.push({ command, resolve })),
    async () => snapshot(1, {}),
    commandId
  )
  await source.load()
  source.save({ a: panel(true, 'new') })
  source.save({ a: panel(true, 'changes') })
  assert.deepEqual(source.read(), { a: panel(true, 'changes') })
  await new Promise(setImmediate)
  const first = requests[0]
  first.resolve(receipt(first.command))
  // The first save's echo can arrive as the next write is queued or in flight.
  source.event({ sequence: 2, update: { kind: 'settingChanged', setting: first.command.setting } })
  await new Promise(setImmediate)
  assert.deepEqual(source.read(), { a: panel(true, 'changes') })
  assert.deepEqual(
    requests.map((request) => request.command.setting),
    [
      { key: 'sidePanels', value: { a: panel(true, 'new') } },
      { key: 'sidePanels', value: { a: panel(true, 'changes') } }
    ]
  )
  requests[1].resolve(receipt(requests[1].command))
  await new Promise(setImmediate)
  // Once nothing is pending, a change from the store is adopted.
  source.event({ sequence: 4, update: { kind: 'settingRemoved', key: 'sidePanels' } })
  assert.deepEqual(source.read(), {})
})

test('a late echo keeps inactive New in the current window while restart omits it', async () => {
  let persisted
  const source = sidePanelSource(
    async (command) => {
      persisted = command.setting
      return receipt(command)
    },
    async () => snapshot(1, {}),
    commandId
  )
  await source.load()
  const local = panel(true, 'changes')
  local.tabs.push({ id: 'new', kind: 'new' })
  source.save({ a: local })
  await new Promise(setImmediate)
  source.event({ sequence: 2, update: { kind: 'settingChanged', setting: persisted } })
  assert.deepEqual(source.read(), { a: local })
  const restarted = sidePanelSource(
    async (command) => receipt(command),
    async () => snapshot(2, persisted.value),
    commandId
  )
  await restarted.load()
  assert.deepEqual(restarted.read(), { a: panel(true, 'changes') })
})

/** A settings store whose side panels know the engine's Sessions; archived rows come in pages of one. */
async function prunedSource(saved, { active, archived, failArchived = false }) {
  const saves = []
  const reads = []
  const store = new SettingsStore(
    async (command) => {
      if (command.kind === 'saveSetting') saves.push(command.setting.value)
      return receipt(command)
    },
    async () => snapshot(1, saved),
    commandId,
    async (query) => {
      reads.push(query)
      if (failArchived) throw new Error('Archive unavailable')
      const start = Number(query.cursor ?? 0)
      const rows = archived.slice(start, start + 1).map((sessionId) => ({ sessionId }))
      return { sessions: rows, nextCursor: start + 1 < archived.length ? String(start + 1) : null }
    }
  )
  await store.load()
  store.sidePanels.sessions(partialWire({ sessions: active.map((id) => ({ id })) }))
  for (let turn = 0; turn < 5; turn++) await new Promise(setImmediate)
  return { panels: store.sidePanels, saves, reads }
}

test('a Session deleted while the app was closed loses its panel; an archived one keeps it', async () => {
  const saved = { work: panel(true, 'changes'), older: panel(false, 'new'), deleted: panel(true, 'changes') }
  const { panels, saves, reads } = await prunedSource(saved, { active: ['work'], archived: ['other', 'older'] })
  assert.deepEqual(Object.keys(panels.read()), ['work', 'older'])
  assert.deepEqual(Object.keys(saves.at(-1)), ['work', 'older'], 'the pruned map is saved')
  assert.equal(reads.length, 2, 'the archived list is read through its last page')

  // A later save that still carries the deleted Session does not persist it.
  panels.save({ ...panels.read(), deleted: panel(true, 'new') })
  assert.deepEqual(Object.keys(saves.at(-1)), ['work', 'older'])
  assert.equal(panels.read().deleted, undefined)
})

test('deletion and creation after the snapshot prune and keep without another archived read', async () => {
  const { panels, saves, reads } = await prunedSource(
    { work: panel(true, 'changes') },
    { active: ['work'], archived: [] }
  )
  assert.equal(reads.length, 0, 'every saved Session is active')
  panels.sessions(partialWire({ sessions: [{ id: 'fresh' }] }))
  panels.sessionEvent({ kind: 'sessionArchived', sessionId: 'work' })
  panels.save({ ...panels.read(), fresh: panel(true, 'new') })
  panels.sessionEvent({ kind: 'sessionRemoved', sessionId: 'fresh' })
  await new Promise(setImmediate)
  assert.equal(reads.length, 0)
  assert.deepEqual(Object.keys(saves.at(-1)), ['work'])
})

test('a failed archived read prunes nothing', async () => {
  const saved = { work: panel(true, 'changes'), unknown: panel(true, 'new') }
  const { panels, saves } = await prunedSource(saved, { active: ['work'], archived: [], failArchived: true })
  assert.deepEqual(Object.keys(panels.read()), ['work', 'unknown'])
  assert.equal(saves.length, 0)
})

test('a Session restored while the archived list is read keeps its panel', async () => {
  // Gemini review (2026-12-05): the read compared against the Session list taken before it began.
  const saves = []
  let finishRead
  const store = new SettingsStore(
    async (command) => {
      if (command.kind === 'saveSetting') saves.push(command.setting.value)
      return receipt(command)
    },
    async () => snapshot(1, { work: panel(true, 'changes'), restored: panel(true, 'changes') }),
    commandId,
    () => new Promise((resolve) => (finishRead = resolve))
  )
  await store.load()
  store.sidePanels.sessions(partialWire({ sessions: [{ id: 'work' }] }))
  await new Promise(setImmediate)
  // Restored from the archive while the list was being read: it is active again and not archived.
  store.sidePanels.sessions(partialWire({ sessions: [{ id: 'work' }, { id: 'restored' }] }))
  finishRead({ sessions: [], nextCursor: null })
  for (let turn = 0; turn < 5; turn++) await new Promise(setImmediate)
  assert.deepEqual(Object.keys(store.sidePanels.read()), ['work', 'restored'])
  assert.equal(saves.length, 0, 'nothing is pruned')
})

test('an archived read begun before a reconnect prunes nothing', async () => {
  const saves = []
  const reads = []
  const store = new SettingsStore(
    async (command) => {
      if (command.kind === 'saveSetting') saves.push(command.setting.value)
      return receipt(command)
    },
    async () => snapshot(1, { work: panel(true, 'changes'), elsewhere: panel(true, 'new') }),
    commandId,
    () => new Promise((resolve) => reads.push(resolve))
  )
  await store.load()
  store.sidePanels.sessions(partialWire({ sessions: [{ id: 'work' }] }))
  await new Promise(setImmediate)
  store.sidePanels.resync()
  // The new connection lists the Session the stale read would have called deleted.
  store.sidePanels.sessions(partialWire({ sessions: [{ id: 'work' }, { id: 'elsewhere' }] }))
  reads[0]({ sessions: [], nextCursor: null })
  for (let turn = 0; turn < 5; turn++) await new Promise(setImmediate)
  assert.deepEqual(Object.keys(store.sidePanels.read()), ['work', 'elsewhere'])
  assert.equal(saves.length, 0)
})
