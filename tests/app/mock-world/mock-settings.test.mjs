import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockSettings } from '../../../apps/desktop/src/mock/mock-settings.ts'

function fixture(validateTitle) {
  const clock = new MockClock()
  const commits = []
  const settings = new MockSettings({
    clock,
    validateTitle,
    onCommitted: (values) => commits.push(values)
  })
  return { clock, commits, settings }
}

test('rapid edits merge and publish one committed result after the final autosave delay', () => {
  const { clock, commits, settings } = fixture()
  const events = []
  settings.subscribe(() => events.push(settings.read().status))
  const initial = structuredClone(settings.read().committed)
  assert.deepEqual(initial.detail, { reasoning: 'folded', toolCalls: 'folded', commandOutput: 'folded' })
  assert.equal(initial.autoContinue, false)
  assert.equal(initial.keepRunning, false)
  assert.deepEqual(initial.titleModel, { providerInstance: 'default', model: 'gpt-6-luna', effort: 'medium' })
  assert.equal(initial.editor, 'system')
  settings.update({ detail: { reasoning: 'open' }, autoContinue: true })
  clock.advance(200)
  settings.update({ detail: { toolCalls: 'open' }, editor: 'cursor' })
  clock.advance(299)
  assert.equal(settings.read().status, 'saving')
  assert.deepEqual(settings.read().committed, initial)
  assert.deepEqual(commits, [])
  clock.advance(1)
  assert.equal(settings.read().status, 'saved')
  assert.deepEqual(settings.read().committed.detail, {
    reasoning: 'open',
    toolCalls: 'open',
    commandOutput: 'folded'
  })
  assert.equal(settings.read().committed.editor, 'cursor')
  assert.equal(settings.read().committed.autoContinue, true)
  assert.deepEqual(commits, [settings.read().committed])
  assert.deepEqual(events, ['saving', 'saving', 'saved'])
  commits[0].detail.reasoning = 'hidden'
  assert.equal(settings.read().committed.detail.reasoning, 'open')
})

test('save failure keeps the draft and confirmed values until a successful retry', () => {
  const { clock, commits, settings } = fixture()
  const before = structuredClone(settings.read().committed)
  settings.setProfile('save-failure')
  settings.update({ autoContinue: true, detail: { commandOutput: 'open' } })
  clock.advance(300)
  assert.equal(settings.read().status, 'error')
  assert.match(settings.read().error, /save/i)
  assert.equal(settings.read().draft.autoContinue, true)
  assert.equal(settings.read().draft.detail.commandOutput, 'open')
  assert.deepEqual(settings.read().committed, before)
  assert.deepEqual(commits, [])
  settings.setProfile('ready')
  settings.retry()
  assert.equal(settings.read().status, 'saving')
  clock.advance(299)
  assert.deepEqual(settings.read().committed, before)
  clock.advance(1)
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.autoContinue, true)
  assert.equal(settings.read().committed.detail.commandOutput, 'open')
  assert.equal(commits.length, 1)
})

test('an unavailable committed title choice is retained while invalid new choices cannot be saved', () => {
  let available = false
  const { clock, commits, settings } = fixture((selection) =>
    available && selection.model === 'claude-haiku-5-5' ? undefined : 'Selected title model is unavailable.'
  )
  const originalTitle = structuredClone(settings.read().committed.titleModel)
  settings.update({ autoContinue: true })
  clock.advance(300)
  assert.equal(settings.read().committed.autoContinue, true)
  assert.deepEqual(settings.read().committed.titleModel, originalTitle)
  settings.update({ titleModel: { providerInstance: 'other', model: 'unknown', effort: null } })
  assert.equal(settings.read().status, 'error')
  assert.match(settings.read().error, /unavailable/i)
  settings.update({ editor: 'vscode' })
  clock.advance(300)
  assert.equal(settings.read().status, 'error')
  assert.deepEqual(settings.read().committed.titleModel, originalTitle)
  assert.equal(settings.read().committed.editor, 'system')
  assert.equal(settings.read().draft.editor, 'vscode')
  available = true
  settings.update({ titleModel: { providerInstance: 'claude-default', model: 'claude-haiku-5-5', effort: 'low' } })
  clock.advance(300)
  assert.equal(settings.read().committed.editor, 'vscode')
  assert.equal(settings.read().committed.titleModel.providerInstance, 'claude-default')
  assert.equal(commits.length, 2)
})

test('title selection is revalidated at commit and the same draft can be retried', () => {
  let valid = true
  const { clock, commits, settings } = fixture(() => (valid ? undefined : 'Title model was removed.'))
  settings.update({ titleModel: { providerInstance: 'other', model: 'model', effort: null } })
  valid = false
  clock.advance(300)
  assert.equal(settings.read().status, 'error')
  assert.equal(settings.read().draft.titleModel.providerInstance, 'other')
  assert.equal(settings.read().committed.titleModel.providerInstance, 'default')
  assert.deepEqual(commits, [])
  valid = true
  settings.retry()
  clock.advance(300)
  assert.equal(settings.read().status, 'saved')
  assert.equal(settings.read().committed.titleModel.providerInstance, 'other')
  assert.equal(commits.length, 1)
})

test('restart discards unsaved or failed edits and fences old autosave callbacks', () => {
  const { clock, commits, settings } = fixture()
  settings.update({ editor: 'cursor' })
  clock.advance(300)
  settings.update({ autoContinue: true, detail: { reasoning: 'hidden' } })
  clock.advance(200)
  settings.restart()
  assert.equal(settings.read().status, 'saved')
  assert.deepEqual(settings.read().draft, settings.read().committed)
  assert.equal(settings.read().draft.editor, 'cursor')
  assert.equal(settings.read().draft.autoContinue, false)
  clock.advance(1000)
  assert.equal(commits.length, 1)
  assert.equal(settings.read().committed.detail.reasoning, 'folded')
  settings.setProfile('save-failure')
  settings.update({ editor: 'vscode' })
  clock.advance(300)
  assert.equal(settings.read().status, 'error')
  settings.restart()
  assert.equal(settings.read().error, null)
  assert.equal(settings.read().draft.editor, 'cursor')
  assert.equal(commits.length, 1)
})

test('reverting a pending edit and closing both fence the scheduled save', () => {
  const { clock, commits, settings } = fixture()
  let events = 0
  const unsubscribe = settings.subscribe(() => events++)
  settings.update({ autoContinue: true })
  settings.update({ autoContinue: false })
  clock.advance(300)
  assert.equal(settings.read().status, 'saved')
  assert.deepEqual(commits, [])
  unsubscribe()
  settings.update({ editor: 'vscode' })
  settings.close()
  settings.update({ autoContinue: true })
  settings.retry()
  settings.restart()
  clock.advance(300)
  assert.equal(settings.read().committed.editor, 'system')
  assert.equal(settings.read().committed.autoContinue, false)
  assert.deepEqual(commits, [])
  assert.equal(events, 2)
})
