import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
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

test('only matching tab titles across computers show their computer names without hovering', async (t) => {
  const hooks = registerHooks({
    load(url, context, nextLoad) {
      if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
      return nextLoad(url, context)
    }
  })
  t.after(() => hooks.deregister())
  const React = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { SessionTabStrip } = await import('../src/components/session-tabs/session-tab-strip')
  const studio = { name: 'Studio', remote: true, connection: 'connected' as const }
  const server = { ...studio, name: 'Server' }
  const tabs = [
    { id: 'one', title: 'New session', draft: true, computer: studio },
    { id: 'two', title: 'New session', draft: true, computer: server },
    { id: 'three', title: 'Review', computer: studio },
    { id: 'four', title: 'Review', computer: studio }
  ]
  const dom = new JSDOM(
    renderToStaticMarkup(
      <TooltipProvider>
        <SessionTabStrip tabs={tabs} onSelect={() => {}} onClose={() => {}} />
      </TooltipProvider>
    )
  )
  t.after(() => dom.window.close())
  const { document } = dom.window
  for (const hidden of document.querySelectorAll('.sr-only')) hidden.remove()
  const labels = [...document.querySelectorAll('[data-tab-handle]')].map((tab) => tab.textContent)
  assert.match(labels[0]!, /Studio/)
  assert.match(labels[1]!, /Server/)
  assert.deepEqual(labels.slice(2), ['Review', 'Review'])
  assert.ok(document.querySelector('[aria-label="Close New session · Server"]'))
})
