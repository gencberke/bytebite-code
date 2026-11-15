import assert from 'node:assert/strict'
import { test } from 'node:test'
import { RealAppearance } from '../../apps/desktop/src/real-source/appearance-source.ts'

const saved = {
  mode: 'dark',
  colorTheme: 'warm',
  translucentSidebar: true,
  translucentConversation: false,
  transparency: 'high',
  material: 'liquidGlass',
  motion: 'reduced'
}
const receipt = (command, patch = {}) => ({
  commandId: command.commandId,
  accepted: true,
  sessionId: null,
  turnId: null,
  projectId: null,
  error: null,
  ...patch
})
const snapshot = (sequence, value) => ({
  sequence,
  settings: value === undefined ? [] : [{ key: 'appearance', value }]
})
let id = 0
const commandId = () => `command-${++id}`

test('a saved value from another version keeps the fields it can read and defaults the rest', async () => {
  const source = new RealAppearance(
    async (command) => receipt(command),
    async () =>
      snapshot(4, { ...saved, colorTheme: 'sepia', transparency: 7, material: 'mica', motion: 'slow', extra: true }),
    commandId
  )
  await source.load()
  assert.deepEqual(source.read().committed, {
    ...saved,
    colorTheme: 'neutral',
    transparency: 'medium',
    material: 'frosted',
    motion: 'system'
  })
  assert.deepEqual(source.read().draft, source.read().committed)
})

test('a failed save returns the window to the saved appearance and Retry stores the attempted value', async () => {
  const sent = []
  let refuse = true
  const source = new RealAppearance(
    async (command) => {
      sent.push(command)
      return refuse ? receipt(command, { accepted: false, error: 'Storage is unavailable' }) : receipt(command)
    },
    async () => snapshot(1, saved),
    commandId
  )
  await source.load()
  const save = source.update({ colorTheme: 'cool' })
  assert.equal(source.read().draft.colorTheme, 'cool', 'the choice shows while it saves')
  assert.equal(source.read().status, 'saving')
  await save
  assert.equal(source.read().status, 'error')
  assert.equal(source.read().error, 'Storage is unavailable')
  assert.deepEqual(source.read().draft, saved)

  refuse = false
  await source.retry()
  assert.equal(source.read().status, 'saved')
  assert.deepEqual(sent.at(-1).setting, { key: 'appearance', value: { ...saved, colorTheme: 'cool' } })
})

test('changes older than the read are ignored and newer ones, including removal, are adopted', async () => {
  const source = new RealAppearance(
    async (command) => receipt(command),
    async () => snapshot(10, saved),
    commandId
  )
  await source.load()
  source.event({
    sequence: 9,
    update: { kind: 'settingChanged', setting: { key: 'appearance', value: { mode: 'light' } } }
  })
  assert.equal(source.read().committed.mode, 'dark')
  source.event({ sequence: 11, update: { kind: 'settingChanged', setting: { key: 'other', value: 1 } } })
  source.event({
    sequence: 12,
    update: { kind: 'settingChanged', setting: { key: 'appearance', value: { mode: 'light' } } }
  })
  assert.equal(source.read().draft.mode, 'light')
  assert.equal(source.read().draft.colorTheme, 'neutral')
  source.event({ sequence: 13, update: { kind: 'settingRemoved', key: 'appearance' } })
  assert.equal(source.read().draft.mode, 'system')
})
