import assert from 'node:assert/strict'
import { test } from 'node:test'
import { RealSidePanels } from '../../apps/desktop/src/real-source/side-panel-source.ts'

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

test('a restart reopens each Session on the panel it left, dropping entries that do not decode', async () => {
  const stored = { a: { open: true, tool: 'changes' }, b: { open: false }, c: { open: 'yes' }, d: 7 }
  const source = new RealSidePanels(
    async (command) => receipt(command),
    async () => snapshot(3, stored),
    commandId
  )
  await source.load()
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' }, b: { open: false } })
})

test('a change shows at once, is saved under one key and survives the echo of an older save', async () => {
  const requests = []
  const source = new RealSidePanels(
    (command) => new Promise((resolve) => requests.push({ command, resolve })),
    async () => snapshot(1, {}),
    commandId
  )
  await source.load()
  source.save({ a: { open: true } })
  source.save({ a: { open: true, tool: 'changes' } })
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' } })
  assert.deepEqual(
    requests.map((request) => request.command.setting),
    [
      { key: 'sidePanels', value: { a: { open: true } } },
      { key: 'sidePanels', value: { a: { open: true, tool: 'changes' } } }
    ]
  )
  // The first save's echo arrives while the second is still in flight: the window keeps its state.
  source.event({ sequence: 2, update: { kind: 'settingChanged', setting: requests[0].command.setting } })
  assert.deepEqual(source.read(), { a: { open: true, tool: 'changes' } })
  for (const request of requests) request.resolve(receipt(request.command))
  await new Promise((resolve) => setTimeout(resolve, 0))
  // Once nothing is pending, a change from the store is adopted.
  source.event({ sequence: 4, update: { kind: 'settingRemoved', key: 'sidePanels' } })
  assert.deepEqual(source.read(), {})
})
