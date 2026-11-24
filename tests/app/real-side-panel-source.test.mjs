import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'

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
