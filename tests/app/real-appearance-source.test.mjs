import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'

const saved = {
  mode: 'dark',
  colorTheme: 'warm',
  providerColors: false,
  contrast: 100,
  translucency: 'medium',
  motion: 'reduced',
  newSessionScene: 'orbit',
  sceneMovement: 'slow',
  sceneStrength: 'bold',
  sceneBehindText: 'visible',
  sceneInSessions: true,
  font: 'geist',
  uiFontSize: 15,
  codeFontSize: 13,
  conversationFont: 'serif',
  conversationFontSize: 18,
  codeFont: 'classic',
  lightColors: null,
  darkColors: { accent: '#ff5fa2', background: '#101014', text: '#eeeef2', sidebar: '#2b1d3a' }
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

/** The appearance view of a settings store, which owns the reads and events. */
function appearanceSource(submit, read, commandId) {
  const store = new SettingsStore(submit, read, commandId)
  return Object.assign(store.appearance, { load: () => store.load(), event: (event) => store.event(event) })
}

test('a saved value from another version keeps the fields it can read and defaults the rest', async () => {
  const source = appearanceSource(
    async (command) => receipt(command),
    async () =>
      snapshot(4, {
        ...saved,
        colorTheme: 'sepia',
        providerColors: 'off',
        contrast: 'loud',
        translucency: 'mica',
        motion: 'slow',
        newSessionScene: 'volcano',
        sceneMovement: 'warp',
        sceneStrength: 2,
        sceneBehindText: 'gone',
        sceneInSessions: 'yes',
        conversationFont: 'comic',
        conversationFontSize: 60,
        codeFont: 7,
        darkColors: { accent: 'pink', background: '#101014', text: '#eeeef2' },
        uiFontSize: 30,
        codeFontSize: '13',
        extra: true
      }),
    commandId
  )
  await source.load()
  assert.deepEqual(source.read().committed, {
    ...saved,
    colorTheme: 'neutral',
    providerColors: true,
    contrast: 50,
    conversationFont: 'system',
    conversationFontSize: 14,
    codeFont: 'system',
    darkColors: null,
    translucency: 'off',
    motion: 'full',
    newSessionScene: 'ocean',
    sceneMovement: 'normal',
    sceneStrength: 'standard',
    sceneBehindText: 'clear',
    sceneInSessions: false,
    uiFontSize: 14,
    codeFontSize: 12
  })
  assert.deepEqual(source.read().draft, source.read().committed)
})

test('a scene of the user’s own is read back by its file name', async () => {
  for (const [stored, shown] of [
    [{ custom: 'bay.json' }, { custom: 'bay.json' }],
    ['none', 'none'],
    [{ custom: 5 }, 'ocean']
  ]) {
    const source = appearanceSource(
      async (command) => receipt(command),
      async () => snapshot(1, { newSessionScene: stored }),
      commandId
    )
    await source.load()
    assert.deepEqual(source.read().committed.newSessionScene, shown)
  }
})

test('the conversation starts from the interface’s type until it has its own', async () => {
  const source = appearanceSource(
    async (command) => receipt(command),
    async () => snapshot(1, { font: 'geist', uiFontSize: 16, contrast: 'high' }),
    commandId
  )
  await source.load()
  const { conversationFont, conversationFontSize, contrast } = source.read().committed
  assert.deepEqual([conversationFont, conversationFontSize, contrast], ['geist', 16, 100])
})

test('a saved interface size is read down to 10 px', async () => {
  for (const [stored, shown] of [
    [10, 10],
    [9, 14]
  ]) {
    const source = appearanceSource(
      async (command) => receipt(command),
      async () => snapshot(1, { uiFontSize: stored }),
      commandId
    )
    await source.load()
    assert.equal(source.read().committed.uiFontSize, shown)
  }
})

test('legacy translucency values and pre-D-59 switches migrate to the offered levels', async () => {
  const load = async (/** @type {Record<string, unknown>} */ value) => {
    const source = appearanceSource(
      async (command) => receipt(command),
      async () => snapshot(1, value),
      commandId
    )
    await source.load()
    return source.read().committed.translucency
  }
  assert.equal(await load({ translucency: 'translucent' }), 'medium')
  assert.equal(await load({ translucency: 'liquidGlass' }), 'medium')
  assert.equal(await load({ translucency: 'min' }), 'min')
  assert.equal(await load({ translucency: 'low' }), 'low')
  assert.equal(await load({ translucency: 'mediumLow' }), 'mediumLow')
  assert.equal(await load({ translucency: 'high' }), 'high')
  assert.equal(await load({ translucency: 'max' }), 'max')
  assert.equal(await load({ translucentSidebar: false, material: 'liquidGlass' }), 'off')
  assert.equal(await load({ translucentComposer: true, transparency: 'high' }), 'high')
  assert.equal(await load({ translucentSidebar: true, transparency: 'low' }), 'medium')
  assert.equal(await load({ translucentConversation: true, material: 'liquidGlass' }), 'medium')
  assert.equal(await load({ translucency: 'off', translucentSidebar: true }), 'off')
})

test('a failed save returns the window to the saved appearance and Retry stores the attempted value', async () => {
  const sent = []
  let refuse = true
  const source = appearanceSource(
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

test('an old failure cannot replace a newer appearance choice that is still saving', async () => {
  const requests = []
  const source = appearanceSource(
    (command) => new Promise((resolve) => requests.push({ command, resolve })),
    async () => snapshot(1, saved),
    commandId
  )
  await source.load()
  const first = source.update({ contrast: 10 })
  await new Promise(setImmediate)
  // A drag passes many values while the first save is out.
  const passed = [20, 30, 40].map((contrast) => source.update({ contrast }))
  const last = source.update({ contrast: 60 })
  requests[0].resolve(receipt(requests[0].command, { accepted: false, error: 'Old save failed' }))
  await Promise.all([first, ...passed])
  await new Promise(setImmediate)

  assert.equal(source.read().status, 'saving')
  assert.equal(source.read().draft.contrast, 60)
  assert.deepEqual(
    requests.map(({ command }) => command.setting.value.contrast),
    [10, 60],
    'only where the drag landed is stored'
  )
  requests[1].resolve(receipt(requests[1].command))
  await last
  assert.equal(source.read().status, 'saved')
  assert.equal(source.read().draft.contrast, 60)
})

test('changes older than the read are ignored and newer ones, including removal, are adopted', async () => {
  const source = appearanceSource(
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
