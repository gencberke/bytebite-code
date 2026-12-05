import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { CommandReceipt, EngineEvent, SettingsSnapshot } from '../../apps/desktop/src/generated/contracts.ts' */

const auto = 'general.autoContinue'
const view = 'sessionView'
/** @type {(sequence: number, settings?: Record<string, unknown>) => SettingsSnapshot} */
const snapshot = (sequence, settings = {}) => ({
  sequence,
  settings: Object.entries(settings).map(([key, value]) => ({ key, value }))
})
/** @type {(sequence: number, key: string, value: unknown) => EngineEvent} */
const changed = (sequence, key, value) => ({ sequence, update: { kind: 'settingChanged', setting: { key, value } } })
/** @type {(accepted: boolean, error?: string | null) => CommandReceipt} */
const receipt = (accepted, error = null) => partialWire({ accepted, error })

/**
 * The settings source sends only saveSetting and clearSetting commands; the tests read their fields directly.
 * @param {{
 *   read?: () => Promise<SettingsSnapshot>
 *   submit?: (command: any) => Promise<CommandReceipt>
 * }} [options]
 */
function source({ read = async () => snapshot(0), submit = async () => receipt(true) } = {}) {
  let id = 0
  const store = new SettingsStore(submit, read, () => String(++id))
  // The settings form as a view of the store, which owns the reads and events.
  return Object.assign(store.settings, {
    load: () => store.load(),
    /** @param {EngineEvent} event */
    event: (event) => store.event(event)
  })
}

test('startup read can be retried and each key rejects stale reads, changes and removals independently', async () => {
  let fail = true
  const settings = source({
    read: async () => {
      if (fail) throw new Error('Read unavailable')
      return snapshot(4, { [auto]: false, [view]: { reasoning: 'hidden', toolCalls: 'unknown', future: 'ignored' } })
    }
  })
  await settings.load()
  assert.deepEqual(settings.read().load, { status: 'error', error: 'Read unavailable' })
  fail = false
  settings.retry()
  settings.event(changed(6, auto, true))
  await setImmediate()
  assert.equal(settings.read().load, undefined)
  assert.equal(settings.read().committed.autoContinue, true)
  assert.deepEqual(settings.read().committed.detail, {
    reasoning: 'hidden',
    toolCalls: 'folded',
    commandOutput: 'folded'
  })
  settings.event({ sequence: 5, update: { kind: 'settingRemoved', key: auto } })
  assert.equal(settings.read().draft.autoContinue, true)
  settings.event({ sequence: 7, update: { kind: 'settingRemoved', key: auto } })
  settings.event({ sequence: 8, update: { kind: 'settingRemoved', key: view } })
  assert.equal(settings.read().draft.autoContinue, false)
  assert.deepEqual(settings.read().draft.detail, { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' })
})

test('quick consecutive choices save in order and a stale acknowledgement preserves the newer draft and event', async () => {
  const writes = []
  const reads = []
  const settings = source({
    read: () => new Promise((resolve) => reads.push(resolve)),
    submit: (command) => new Promise((resolve) => writes.push({ command, resolve }))
  })
  const load = settings.load()
  reads.shift()(snapshot(1))
  await load
  settings.update({ detail: { reasoning: 'hidden' } })
  settings.update({ detail: { commandOutput: 'open' } })
  assert.equal(writes.length, 1)
  assert.equal(settings.read().committed.detail.reasoning, 'folded')
  assert.equal(settings.read().draft.detail.commandOutput, 'open')
  writes[0].resolve(receipt(true))
  await setImmediate()
  const first = { reasoning: 'hidden', toolCalls: 'folded', commandOutput: 'folded' }
  reads.shift()(snapshot(2, { [view]: first }))
  await setImmediate()
  assert.equal(settings.read().status, 'saving')
  assert.deepEqual(settings.read().committed.detail, first)
  const second = { ...first, commandOutput: 'open' }
  assert.deepEqual(
    writes.map(({ command }) => command.setting),
    [
      { key: view, value: first },
      { key: view, value: second }
    ]
  )
  writes[1].resolve(receipt(true))
  await setImmediate()
  const latest = { ...second, toolCalls: 'open' }
  settings.event(changed(4, view, latest))
  reads.shift()(snapshot(3, { [view]: second }))
  await setImmediate()
  assert.equal(settings.read().status, 'saved')
  assert.deepEqual(settings.read().committed.detail, latest)
  assert.deepEqual(settings.read().draft.detail, latest)
})

test('a rejected save retains the draft and Retry creates a new command to save it', async () => {
  let saved = snapshot(1)
  const writes = []
  const settings = source({
    read: async () => saved,
    submit: async (command) => {
      writes.push(command)
      if (writes.length === 1) return receipt(false, 'Read-only storage')
      saved = snapshot(2, { [auto]: command.setting.value })
      return receipt(true)
    }
  })
  await settings.load()
  settings.update({ autoContinue: true })
  await setImmediate()
  assert.equal(settings.read().status, 'error')
  assert.equal(settings.read().error, 'Read-only storage')
  assert.equal(settings.read().draft.autoContinue, true)
  assert.equal(settings.read().committed.autoContinue, false)
  settings.retry()
  assert.equal(settings.read().status, 'saving')
  await setImmediate()
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.autoContinue, true)
  assert.deepEqual(
    writes.map((command) => command.commandId),
    ['1', '2']
  )
})

test('a refused title model stays visible while an unrelated edit saves and survives reloading', async () => {
  const title = { providerInstance: 'codex', model: 'old-model', effort: null }
  const writes = []
  const reason = 'The title model is no longer available'
  let saved = snapshot(1)
  let acceptAutoContinue
  const settings = source({
    read: async () => saved,
    submit: (command) => {
      writes.push(command)
      if (command.setting.key === 'titleModel') return Promise.resolve(receipt(false, reason))
      return new Promise((resolve) => {
        acceptAutoContinue = () => {
          saved = snapshot(2, { [auto]: command.setting.value })
          resolve(receipt(true))
        }
      })
    }
  })
  await settings.load()
  settings.update({ titleModel: title })
  await setImmediate()
  assert.equal(settings.read().error, reason)

  settings.update({ autoContinue: true })
  assert.deepEqual(
    writes.map((command) => command.setting.key),
    ['titleModel', auto]
  )
  assert.equal(settings.read().error, reason)
  acceptAutoContinue()
  await setImmediate()
  assert.equal(settings.read().committed.autoContinue, true)
  assert.equal(settings.read().status, 'error')
  assert.equal(settings.read().error, reason)
  assert.deepEqual(settings.read().draft.titleModel, title)
  assert.equal(settings.read().committed.titleModel, null)

  settings.update({ titleModel: null })
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().error, null)
  assert.equal(writes.length, 2)

  const reloaded = source({ read: async () => saved })
  await reloaded.load()
  assert.equal(reloaded.read().committed.autoContinue, true)
  assert.equal(reloaded.read().committed.titleModel, null)
})

test('Retry resolves an uncertain receipt using the same command id before it sends a newer edit', async () => {
  let saved = snapshot(1)
  const writes = []
  const settings = source({
    read: async () => saved,
    submit: async (command) => {
      writes.push(command)
      if (writes.length === 1) {
        saved = snapshot(2, { [auto]: true })
        throw new Error('Receipt unavailable')
      }
      if (writes.length === 3) saved = snapshot(3, { [auto]: false })
      return receipt(true)
    }
  })
  await settings.load()
  settings.update({ autoContinue: true })
  await setImmediate()
  assert.equal(settings.read().status, 'error')
  settings.update({ autoContinue: false })
  assert.equal(writes.length, 1)
  settings.retry()
  await setImmediate()
  assert.deepEqual(
    writes.map((command) => [command.commandId, command.setting.value]),
    [
      ['1', true],
      ['1', true],
      ['2', false]
    ]
  )
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.autoContinue, false)
})

test('title choice is opt-in, remains committed on failed clear, and reconciles the removal on Retry', async () => {
  const key = 'titleModel'
  const selection = { providerInstance: 'claude', model: 'haiku', effort: null }
  const writes = []
  let current = snapshot(1)
  const settings = source({
    read: async () => current,
    submit: async (command) => {
      writes.push(command)
      if (command.kind === 'saveSetting') {
        current = snapshot(2, { [key]: command.setting.value })
        return receipt(true)
      }
      if (writes.length === 2) return receipt(false, 'Could not clear')
      current = snapshot(3)
      return receipt(true)
    }
  })
  await settings.load()
  assert.equal(settings.read().draft.titleModel, null)
  assert.deepEqual(writes, [])
  settings.update({ titleModel: selection })
  await setImmediate()
  assert.deepEqual(settings.read().committed.titleModel, selection)
  settings.update({ titleModel: null })
  await setImmediate()
  assert.equal(settings.read().status, 'error')
  assert.equal(settings.read().draft.titleModel, null)
  assert.deepEqual(settings.read().committed.titleModel, selection)
  settings.retry()
  await setImmediate()
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.titleModel, null)
  settings.event(changed(2, key, selection))
  assert.equal(settings.read().draft.titleModel, null)
  assert.deepEqual(writes, [
    { kind: 'saveSetting', commandId: '1', setting: { key, value: selection } },
    { kind: 'clearSetting', commandId: '2', key },
    { kind: 'clearSetting', commandId: '3', key }
  ])
})

test('a corrupt saved editor stays unselected until the user commits System', async () => {
  const writes = []
  let current = snapshot(1, { editor: 'unknown' })
  const settings = source({
    read: async () => current,
    submit: async (command) => {
      writes.push(command)
      current = snapshot(2, { editor: command.setting.value })
      return receipt(true)
    }
  })
  await settings.load()
  assert.equal(settings.read().committed.editor, null)
  settings.update({ editor: 'system' })
  await setImmediate()
  assert.deepEqual(
    writes.map((command) => command.setting),
    [{ key: 'editor', value: 'system' }]
  )
  assert.equal(settings.read().committed.editor, 'system')
})

test('default permissions are one level for every provider: saved as a string, cleared for provider defaults (GEN-222)', async () => {
  const key = 'general.defaultRuntimeMode'
  const writes = []
  // The earlier per-provider object reads as no choice, as the engine reads it.
  /** @type {Record<string, unknown>} */
  let saved = { [key]: { Codex: 'full-access' } }
  const settings = source({
    read: async () => snapshot(writes.length + 1, saved),
    submit: async (command) => {
      writes.push(command)
      // The store keeps what the command names, so a save under the wrong key is not read back.
      saved = command.kind === 'saveSetting' ? { [command.setting.key]: command.setting.value } : {}
      return receipt(true)
    }
  })
  await settings.load()
  assert.equal(settings.read().committed.defaultPermission, null)
  settings.update({ defaultPermission: 'full-access' })
  await setImmediate()
  settings.update({ defaultPermission: null })
  await setImmediate()
  assert.deepEqual(
    writes.map((command) => [command.kind, command.setting?.key ?? command.key, command.setting?.value]),
    [
      ['saveSetting', key, 'full-access'],
      ['clearSetting', key, undefined]
    ]
  )
})

test('follow-up behavior reads Steer only when saved as such and saves the choice under its key', async () => {
  const key = 'general.followUpBehavior'
  const writes = []
  const settings = source({
    read: async () => snapshot(1, { [key]: 'later' }),
    submit: async (command) => {
      writes.push(command)
      return receipt(true)
    }
  })
  await settings.load()
  assert.equal(settings.read().committed.followUpBehavior, 'queue')
  settings.update({ followUpBehavior: 'steer' })
  await setImmediate()
  assert.deepEqual(
    writes.map((command) => [command.kind, command.setting?.key, command.setting?.value]),
    [['saveSetting', key, 'steer']]
  )
})

test('a saved follow-up behavior is read back after a reload', async () => {
  /** @type {Record<string, unknown>} */
  let saved = {}
  let sequence = 1
  // One engine store behind two windows' lifetimes: the second load is the reload.
  const options = {
    read: async () => snapshot(sequence, saved),
    submit: async (command) => {
      sequence++
      // The store keeps what the command names, so a save under the wrong key is not read back.
      saved = command.kind === 'saveSetting' ? { [command.setting.key]: command.setting.value } : {}
      return receipt(true)
    }
  }
  const before = source(options)
  await before.load()
  before.update({ followUpBehavior: 'steer' })
  await setImmediate()
  assert.equal(before.read().status, 'saved')

  const after = source(options)
  await after.load()
  assert.equal(after.read().committed.followUpBehavior, 'steer')
  after.update({ followUpBehavior: 'queue' })
  await setImmediate()
  const again = source(options)
  await again.load()
  assert.equal(again.read().committed.followUpBehavior, 'queue')
})

test('file link destination defaults independently of the editor and uses only a committed save', async () => {
  const key = 'general.fileLinkTarget'
  let refuse = true
  let saved = snapshot(1, { editor: 'cursor' })
  const settings = source({
    read: async () => saved,
    submit: async ({ setting }) => {
      assert.deepEqual(setting, { key, value: 'editor' })
      if (refuse) return receipt(false, 'Read-only settings')
      saved = snapshot(3, { editor: 'cursor', [key]: setting.value })
      return receipt(true)
    }
  })
  await settings.load()
  assert.equal(settings.read().committed.fileLinkTarget, 'side-panel')
  settings.event(changed(2, key, 'unknown'))
  assert.equal(settings.read().committed.fileLinkTarget, 'side-panel')
  settings.update({ fileLinkTarget: 'editor' })
  await setImmediate()
  assert.equal(settings.read().draft.fileLinkTarget, 'editor')
  assert.equal(settings.read().committed.fileLinkTarget, 'side-panel')
  assert.equal(settings.read().status, 'error')
  refuse = false
  settings.retry()
  await setImmediate()
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.fileLinkTarget, 'editor')
  const reopened = source({ read: async () => saved })
  await reopened.load()
  assert.equal(reopened.read().committed.fileLinkTarget, 'editor')
})
