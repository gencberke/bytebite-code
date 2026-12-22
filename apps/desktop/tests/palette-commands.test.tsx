import assert from 'node:assert/strict'
import test from 'node:test'
import { appCommands, type AppCommandActions } from '@/components/session-search/app-commands'
import { matchCommands } from '@/components/session-search/palette-commands'
import { isMacPlatform } from '@/lib/platform-keys'
import { matchesShortcut } from '@/lib/shortcuts'

const nothing = () => undefined
const actions: AppCommandActions = {
  newSession: nothing,
  projects: [
    { id: 'ledger', name: 'ledger-api', newSession: nothing },
    { id: 'reader', name: 'Reader', newSession: nothing }
  ],
  addProject: nothing,
  settings: { pages: ['general', 'appearance', 'providers'], open: nothing },
  theme: { current: 'dark', choose: nothing },
  sidebar: { toggle: nothing },
  showShortcuts: nothing
}
const found = (query: string, given = actions) => matchCommands(appCommands(given), query).map((m) => m.command.id)

test('a blank palette suggests a few actions and ">" lists them all', () => {
  assert.deepEqual(found(''), ['new-session', 'add-project', 'settings', 'shortcuts'])
  assert.equal(found('>').length, appCommands(actions).length)
  assert.deepEqual(found('> light'), found('light'))
})

test('every typed word must start a word of the action, and its label counts before its keywords', () => {
  assert.deepEqual(found('new read'), ['new-session:reader'])
  assert.deepEqual(found('eader'), [])
  // "Appearance" is a label; the theme action only knows the word as a keyword.
  assert.deepEqual(found('appear'), ['settings:appearance', 'theme:light', 'theme:system'])
  const [match] = matchCommands(appCommands(actions), 'led')
  assert.deepEqual(match!.labelMatches, [{ start: 15, end: 18 }])
})

test('searching for the open session does not list everything it can do', () => {
  const open = { ...actions, session: { title: 'Fix the reader', stop: nothing, find: nothing } }
  assert.deepEqual(found('fix', open), [])
  assert.deepEqual(found('find', open), ['find'])
})

test('a project is found without typing its accents or its dotted capital', () => {
  const projects = ['İstanbul', 'Çalışma', 'Ağ'.normalize('NFD')].map((name) => ({
    id: name,
    name,
    newSession: nothing
  }))
  const given = { ...actions, projects }
  assert.deepEqual(found('istanbul', given), ['new-session:İstanbul'])
  assert.deepEqual(found('calis', given), ['new-session:Çalışma'])
  assert.deepEqual(found('ÇALIŞ', given), ['new-session:Çalışma'])
  assert.deepEqual(found('new ag', given), [`new-session:${projects[2]!.id}`])
  const [decomposed] = matchCommands(appCommands(given), 'ag')
  assert.deepEqual(decomposed!.labelMatches, [{ start: 15, end: 18 }])
  const [match] = matchCommands(appCommands(given), 'calis')
  assert.deepEqual(match!.labelMatches, [{ start: 15, end: 20 }])
})

test('the palette offers only what the window can do now', () => {
  assert.ok(!found('>').includes('theme:dark'))
  assert.ok(!found('>').includes('settings:usage'))
  assert.ok(!found('>').includes('stop-turn'))
  const open = {
    ...actions,
    session: { title: 'Fix the reader', stop: nothing },
    waiting: { title: 'Deploy', open: nothing }
  }
  assert.equal(found('', open)[0], 'next-waiting')
  assert.ok(found('stop', open).includes('stop-turn'))
})

test('a shortcut on punctuation works where the keyboard types it with Shift or Option', () => {
  const press = (key: string, extra: Partial<Record<'shiftKey' | 'altKey', boolean>> = {}) => ({
    key,
    metaKey: isMacPlatform,
    ctrlKey: !isMacPlatform,
    shiftKey: false,
    altKey: false,
    ...extra
  })
  assert.ok(matchesShortcut(press('/', { shiftKey: true }), 'show-shortcuts'))
  assert.equal(matchesShortcut(press('[', { altKey: true }), 'navigate-back'), isMacPlatform)
  assert.equal(matchesShortcut(press(']', { altKey: true }), 'navigate-forward'), isMacPlatform)
  assert.equal(matchesShortcut(press('/', { altKey: true }), 'show-shortcuts'), isMacPlatform)
  assert.ok(!matchesShortcut(press('n', { shiftKey: true }), 'new-session'))
  assert.ok(!matchesShortcut(press('d'), 'toggle-changes'))
})

test('provider names and CLI commands find Providers and Usage', () => {
  const given: AppCommandActions = { ...actions, settings: { pages: ['providers', 'usage'], open: nothing } }
  for (const name of ['codex', 'claude', 'antigravity', 'agy', 'opencode']) {
    assert.ok(found(name, given).includes('settings:providers'))
    assert.deepEqual(found(name + ' limits', given), ['settings:usage'])
  }
})
