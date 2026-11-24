import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'
import { gate } from './scripted-engine-connection.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { CommandReceipt, EngineEvent, SettingsSnapshot } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {(sequence: number, settings?: Record<string, unknown>) => SettingsSnapshot} */
const snapshot = (sequence, settings = {}) => ({
  sequence,
  settings: Object.entries(settings).map(([key, value]) => ({ key, value }))
})
/** @type {(sequence: number, key: string, value: unknown) => EngineEvent} */
const changed = (sequence, key, value) => ({ sequence, update: { kind: 'settingChanged', setting: { key, value } } })
/** @type {(accepted: boolean, error?: string | null) => CommandReceipt} */
const receipt = (accepted, error = null) => partialWire({ accepted, error })
const detail = { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' }

/** @type {(open: boolean, kind: 'changes' | 'new') => import('../../apps/desktop/src/components/side-panel/side-panels.ts').SidePanel} */
const panel = (open, kind) => ({
  open,
  tabs: [kind === 'new' ? { id: 'new', kind: 'new' } : { id: 'changes', kind: 'changes' }],
  activeTabId: kind
})

test('one startup read fills the theme, the side panels and the settings form, and each event reaches its view once', async () => {
  let reads = 0
  let id = 0
  const store = new SettingsStore(
    async () => receipt(true),
    async () => {
      reads++
      return snapshot(3, {
        appearance: { mode: 'dark' },
        sidePanels: { a: { open: true, tool: 'changes' } },
        'general.autoContinue': true
      })
    },
    () => String(++id)
  )
  const published = { appearance: 0, sidePanels: 0, settings: 0 }
  store.appearance.subscribe(() => published.appearance++)
  store.sidePanels.subscribe(() => published.sidePanels++)
  store.settings.subscribe(() => published.settings++)

  await store.load()
  assert.equal(reads, 1)
  assert.equal(store.appearance.read().draft.mode, 'dark')
  assert.deepEqual(store.sidePanels.read(), { a: panel(true, 'changes') })
  assert.equal(store.settings.read().load, undefined)
  assert.equal(store.settings.read().committed.autoContinue, true)

  Object.assign(published, { appearance: 0, sidePanels: 0, settings: 0 })
  store.event(changed(4, 'appearance', { mode: 'light' }))
  store.event(changed(5, 'sidePanels', { b: { open: true } }))
  store.event(changed(6, 'sessionView', { ...detail, reasoning: 'hidden' }))
  store.event({ sequence: 7, update: { kind: 'settingRemoved', key: 'general.autoContinue' } })
  assert.equal(reads, 1, 'events need no further read')
  assert.equal(store.appearance.read().draft.mode, 'light')
  assert.deepEqual(store.sidePanels.read(), { b: panel(true, 'new') })
  assert.deepEqual(store.settings.read().committed.detail, { ...detail, reasoning: 'hidden' })
  assert.equal(store.settings.read().committed.autoContinue, false)
  assert.deepEqual(published, { appearance: 1, sidePanels: 1, settings: 2 })
})

test('a refused change to one key does not stop a later change to another key in a different view', async () => {
  const reason = 'The title model is no longer available'
  /** @type {any[]} */
  const writes = []
  let saved = snapshot(1)
  let id = 0
  const store = new SettingsStore(
    // The store sends only saveSetting and clearSetting commands; the test reads their fields directly.
    async (/** @type {any} */ command) => {
      writes.push(command)
      if (command.setting?.key === 'titleModel') return receipt(false, reason)
      if (command.setting?.key === 'appearance' && command.setting.value.mode === 'dark')
        return receipt(false, 'Storage is unavailable')
      saved = snapshot(saved.sequence + 1, {
        ...Object.fromEntries(saved.settings.map(({ key, value }) => [key, value])),
        [command.setting.key]: command.setting.value
      })
      return receipt(true)
    },
    async () => saved,
    () => String(++id)
  )
  await store.load()

  // The form's refusal stays on the form; the theme still saves.
  store.settings.update({ titleModel: { providerInstance: 'codex', model: 'old-model', effort: null } })
  await setImmediate()
  assert.equal(store.settings.read().error, reason)
  store.appearance.update({ mode: 'light' })
  await setImmediate()
  assert.equal(store.appearance.read().status, 'saved')
  assert.equal(store.appearance.read().draft.mode, 'light')

  // A refused theme stays on Appearance; the form's next edit and a side panel still save.
  store.appearance.update({ mode: 'dark' })
  await setImmediate()
  assert.equal(store.appearance.read().status, 'error')
  store.settings.update({ autoContinue: true })
  store.sidePanels.save({ a: panel(true, 'new') })
  await setImmediate()
  assert.equal(store.settings.read().committed.autoContinue, true)
  assert.equal(store.settings.read().error, reason, 'the refused title model still shows')
  assert.deepEqual(
    writes.map((command) => command.setting.key),
    ['titleModel', 'appearance', 'appearance', 'general.autoContinue', 'sidePanels']
  )
})

test('rapid appearance and panel edits persist in order without holding back other keys', async () => {
  const firstAppearance = gate()
  const firstPanels = gate()
  const lastPanels = gate()
  const gates = new Map([
    ['appearance', [firstAppearance.promise]],
    ['sidePanels', [firstPanels.promise, lastPanels.promise]]
  ])
  let id = 0
  let saved = snapshot(1)
  const read = async () => saved
  /** @type {SettingsStore} */
  const store = new SettingsStore(
    async (command) => {
      if (command.kind !== 'saveSetting') throw new Error('Expected a setting save')
      const { key, value } = command.setting
      await gates.get(key)?.shift()
      saved = snapshot(saved.sequence + 1, {
        ...Object.fromEntries(saved.settings.map((setting) => [setting.key, setting.value])),
        [key]: value
      })
      store.event(changed(saved.sequence, key, value))
      return receipt(true)
    },
    read,
    () => String(++id)
  )
  await store.load()
  store.appearance.update({ mode: 'dark' })
  store.sidePanels.save({ a: panel(true, 'new') })
  store.appearance.update({ mode: 'light', colorTheme: 'warm' })
  const panels = { a: panel(false, 'new'), b: panel(true, 'changes') }
  store.sidePanels.save(panels)
  store.settings.update({ autoContinue: true })

  assert.equal(store.appearance.read().draft.mode, 'light')
  assert.deepEqual(store.sidePanels.read(), panels)
  await setImmediate()
  assert.equal(store.settings.read().committed.autoContinue, true, 'other settings can save while both keys wait')

  firstAppearance.release()
  await setImmediate()
  assert.equal(store.appearance.read().status, 'saved', 'Appearance can finish while the panels wait')
  lastPanels.release()
  await setImmediate()
  firstPanels.release()
  await setImmediate()

  const reopened = new SettingsStore(
    async () => receipt(true),
    read,
    () => String(++id)
  )
  await reopened.load()
  assert.deepEqual(
    {
      mode: reopened.appearance.read().draft.mode,
      colorTheme: reopened.appearance.read().draft.colorTheme,
      panels: reopened.sidePanels.read()
    },
    { mode: 'light', colorTheme: 'warm', panels }
  )
  assert.equal(store.appearance.read().draft.mode, 'light')
  assert.deepEqual(store.sidePanels.read(), panels)
})
