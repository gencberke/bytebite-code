import assert from 'node:assert/strict'
import test from 'node:test'
import {
  closeSessionTab,
  draftTab,
  followSelection,
  openSessionTabs,
  placeSessionTab,
  visibleSessionTabs,
  type SessionTabs
} from '../src/components/session-tabs/session-tabs'
import { sessionTabs } from '../src/screens/session-list-mapping'
import type { SessionSummary } from '../src/generated/contracts'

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

test('the strip keeps tab order and uses the latest rows only for available Session actions', () => {
  const queue = { entries: [], paused: false, pauseReason: null }
  const row = (patch: Partial<SessionSummary>) => ({ queue, ...patch }) as SessionSummary
  const pinned = row({ id: 'pinned', title: 'Renamed', provider: 'Claude', pinned: true, unread: true })
  const open = row({ id: 'open', title: 'Other', provider: 'Codex', pinned: false, unread: false })
  const unopened = row({ id: 'unopened', title: 'Unopened', provider: 'Codex' })
  const { tabs, rows } = sessionTabs([open.id, draftTab, 'missing', pinned.id], [pinned, unopened, open])
  assert.deepEqual(
    tabs.map(({ id, title, draft, provider }) => [id, title, draft, provider?.mark]),
    [
      ['open', 'Other', undefined, 'codex'],
      [draftTab, 'New session', true, undefined],
      ['missing', 'Session', undefined, undefined],
      ['pinned', 'Renamed', undefined, 'claude']
    ]
  )
  assert.deepEqual(rows.get('open'), open)
  assert.deepEqual(rows.get('pinned'), pinned)
  assert.equal(rows.has('missing'), false)
  assert.equal(rows.has(draftTab), false)
  assert.equal(rows.has('unopened'), false)
})

test('dropping a Session beside the draft preserves it and dragging an existing tab only reorders it', () => {
  const tabs = openSessionTabs(draftTab, ['a', draftTab])
  const opened = followSelection(placeSessionTab(tabs, 'b', draftTab), 'b')
  assert.deepEqual(opened.ids, ['a', 'b', draftTab])
  assert.deepEqual(placeSessionTab(opened, 'a'), { ...opened, ids: ['b', draftTab, 'a'] })
  assert.deepEqual(placeSessionTab(opened, 'b', 'a').ids, ['b', 'a', draftTab])
})
