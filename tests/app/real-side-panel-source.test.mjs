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

test('a restart reopens each Session on the panel it left, dropping entries that do not decode', async () => {
  const stored = { a: { open: true, tool: 'changes' }, b: { open: false }, c: { open: 'yes' }, d: 7 }
  const source = sidePanelSource(
    async (command) => receipt(command),
    async () => snapshot(3, stored),
    commandId
  )
  await source.load()
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' }, b: { open: false } })
})

test('a change shows at once, is saved under one key and survives the echo of an older save', async () => {
  const requests = []
  const source = sidePanelSource(
    (command) => new Promise((resolve) => requests.push({ command, resolve })),
    async () => snapshot(1, {}),
    commandId
  )
  await source.load()
  source.save({ a: { open: true } })
  source.save({ a: { open: true, tool: 'changes' } })
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' } })
  await new Promise(setImmediate)
  const first = requests[0]
  first.resolve(receipt(first.command))
  // The first save's echo can arrive as the next write is queued or in flight.
  source.event({ sequence: 2, update: { kind: 'settingChanged', setting: first.command.setting } })
  await new Promise(setImmediate)
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' } })
  assert.deepEqual(
    requests.map((request) => request.command.setting),
    [
      { key: 'sidePanels', value: { a: { open: true } } },
      { key: 'sidePanels', value: { a: { open: true, tool: 'changes' } } }
    ]
  )
  requests[1].resolve(receipt(requests[1].command))
  await new Promise(setImmediate)
  // Once nothing is pending, a change from the store is adopted.
  source.event({ sequence: 4, update: { kind: 'settingRemoved', key: 'sidePanels' } })
  assert.deepEqual(source.read(), {})
})
