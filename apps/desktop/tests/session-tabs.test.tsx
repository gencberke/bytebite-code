import assert from 'node:assert/strict'
import test from 'node:test'
import {
  closeSessionTab,
  draftTab,
  followSelection,
  openSessionTabs,
  visibleSessionTabs,
  type SessionTabs
} from '../src/components/session-tabs/session-tabs'

/** Closes a tab the way the strip does: the selection then moves to the tab it names. */
const close = (tabs: SessionTabs, id: string) => {
  const result = closeSessionTab(tabs, id)
  return result.select ? followSelection(result.tabs, result.select) : result.tabs
}

test('the tab strip follows the selection like window tabs', () => {
  let tabs = openSessionTabs('a')
  // Choosing another Session in the sidebar shows it in the current tab.
  tabs = followSelection(tabs, 'b')
  assert.deepEqual(tabs.ids, ['b'])
  // + opens the draft beside it; the draft's first message turns that tab into the new Session.
  tabs = followSelection({ ...tabs, besideNext: true }, draftTab)
  assert.deepEqual(tabs.ids, ['b', draftTab])
  tabs = followSelection(tabs, 'c')
  assert.deepEqual(tabs.ids, ['b', 'c'])
  // A Session already open in a tab becomes current there instead of opening twice.
  tabs = followSelection(tabs, 'b')
  assert.deepEqual(tabs, { ids: ['b', 'c'], current: 'b', besideNext: false })
})

test('closing tabs moves the selection to a neighbour and never empties the strip', () => {
  let tabs: SessionTabs = { ids: ['a', 'b', 'c'], current: 'b', besideNext: false }
  // Closing a tab that is not current leaves the selection alone.
  assert.deepEqual(closeSessionTab(tabs, 'a'), { tabs: { ...tabs, ids: ['b', 'c'] } })
  // Closing the current tab selects the one that slides into its place, else the one before it.
  tabs = close(tabs, 'b')
  assert.deepEqual([tabs.ids, tabs.current], [['a', 'c'], 'c'])
  tabs = close(tabs, 'c')
  assert.deepEqual([tabs.ids, tabs.current], [['a'], 'a'])
  // Closing the last tab leaves the draft's tab.
  tabs = close(tabs, 'a')
  assert.deepEqual([tabs.ids, tabs.current], [[draftTab], draftTab])
})

test('a deleted Session loses its tab, and its place takes the next selection', () => {
  const tabs: SessionTabs = { ids: ['a', 'gone', draftTab], current: 'gone', besideNext: false }
  const exists = (id: string) => id === 'a'
  // The current tab stays drawn until the selection moves; the draft's tab always does.
  assert.deepEqual(visibleSessionTabs(tabs, exists), ['a', 'gone', draftTab])
  assert.deepEqual(visibleSessionTabs(followSelection(tabs, 'a'), exists), ['a', draftTab])
  assert.deepEqual(followSelection(tabs, 'b').ids, ['a', 'b', draftTab])
})
