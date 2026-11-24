import assert from 'node:assert/strict'
import { test } from 'node:test'
import { sidePanelsFromSetting } from '../../apps/desktop/src/app-source/side-panel-source.ts'
import {
  canOpenFileTab,
  closePanelTab,
  fileTabId,
  fileTabLimit,
  movePanelTab,
  selectPanelTab,
  showFileTab,
  showNewPanelTab,
  showPanelTool,
  sidePanelOf,
  togglePanelTool,
  toggleSidePanel
} from '../../apps/desktop/src/components/side-panel/side-panels.ts'
import { sidePanelStore } from '../../apps/desktop/src/screens/side-panel-mapping.ts'

const ids = (panel) => panel.tabs.map((tab) => tab.id)

test('visibility, tab order and active tab are independent per Session and survive a restart', () => {
  let panels = showPanelTool({}, 'a', 'changes')
  panels = showPanelTool(panels, 'a', 'files')
  panels = movePanelTab(panels, 'a', 'files', 'changes')
  panels = toggleSidePanel(panels, 'a')
  panels = toggleSidePanel(panels, 'b')
  panels = showFileTab(panels, 'b', { path: 'notes.md', line: 9, endLine: 12 })
  panels = showNewPanelTab(panels, 'b')

  const restored = sidePanelsFromSetting(JSON.parse(JSON.stringify(panels)))
  assert.deepEqual(ids(restored.a), ['files', 'changes'])
  assert.equal(restored.a.open, false)
  assert.equal(restored.a.activeTabId, 'files')
  assert.equal(toggleSidePanel(restored, 'a').a.activeTabId, 'files')
  assert.equal(restored.b.open, true)
  assert.equal(restored.b.activeTabId, 'new')
  assert.deepEqual(restored.b.tabs[0], { kind: 'file', id: 'file:notes.md', path: 'notes.md', line: 9, endLine: 12 })
  assert.equal(sidePanelOf(restored, 'unvisited').open, false)
})

test('New is singleton, replaces in place, and is consumed when its tile already has a tab', () => {
  let panels = showPanelTool({}, 'a', 'changes')
  panels = showNewPanelTab(panels, 'a')
  assert.equal(showNewPanelTab(panels, 'a'), panels)
  panels = movePanelTab(panels, 'a', 'new', 'changes')
  panels = showPanelTool(panels, 'a', 'files')
  assert.deepEqual(ids(panels.a), ['files', 'changes'])
  panels = showNewPanelTab(panels, 'a')
  panels = showPanelTool(panels, 'a', 'changes')
  assert.deepEqual(ids(panels.a), ['files', 'changes'])
  assert.equal(panels.a.activeTabId, 'changes')
})

test('active close takes the right neighbor, then the left, and closing the sole New hides the panel', () => {
  let panels = showPanelTool({}, 'a', 'changes')
  panels = showPanelTool(panels, 'a', 'files')
  panels = showFileTab(panels, 'a', { path: 'notes.md' })
  panels = selectPanelTab(panels, 'a', 'files')
  panels = closePanelTab(panels, 'a', 'files')
  assert.equal(panels.a.activeTabId, fileTabId('notes.md'))
  panels = showNewPanelTab(panels, 'a')
  panels = selectPanelTab(panels, 'a', fileTabId('notes.md'))
  panels = closePanelTab(panels, 'a', 'new')
  assert.equal(panels.a.activeTabId, fileTabId('notes.md'), 'closing an inactive tab leaves selection intact')
  panels = closePanelTab(panels, 'a', fileTabId('notes.md'))
  assert.equal(panels.a.activeTabId, 'changes')
  panels = closePanelTab(panels, 'a', 'changes')
  assert.deepEqual(ids(panels.a), ['new'])
  assert.equal(panels.a.open, true)
  panels = closePanelTab(panels, 'a', 'new')
  assert.equal(panels.a.open, false)
  assert.deepEqual(ids(panels.a), [])
  assert.equal(toggleSidePanel(panels, 'a').a.activeTabId, 'new')
})

test('Changes shortcut opens or activates Changes and hides it in place when already active', () => {
  let panels = togglePanelTool({}, 'a', 'changes')
  assert.equal(panels.a.activeTabId, 'changes')
  panels = showNewPanelTab(panels, 'a')
  panels = togglePanelTool(panels, 'a', 'changes')
  assert.deepEqual(ids(panels.a), ['changes', 'new'])
  panels = togglePanelTool(panels, 'a', 'changes')
  assert.equal(panels.a.open, false)
  assert.deepEqual(ids(panels.a), ['changes', 'new'])
  assert.deepEqual(ids(sidePanelsFromSetting(panels).a), ['changes'], 'inactive New does not survive restart')
})

test('the file tab limit lets an existing path reopen and preserves its last position', () => {
  let panels = {}
  for (let i = 0; i < fileTabLimit; i++) panels = showFileTab(panels, 'a', { path: `file-${i}`, line: i + 1 })
  assert.equal(canOpenFileTab(panels.a.tabs, 'overflow'), false)
  assert.equal(showFileTab(panels, 'a', { path: 'overflow' }), panels)
  panels = showFileTab(panels, 'a', { path: 'file-0' })
  assert.equal(panels.a.activeTabId, 'file:file-0')
  assert.equal(panels.a.tabs[0].line, 1)
  panels = showFileTab(panels, 'a', { path: 'file-0', line: 5, endLine: 6 })
  const first = panels.a.tabs[0].reveal
  panels = showFileTab(panels, 'a', { path: 'file-0', line: 5, endLine: 6 })
  assert.notEqual(panels.a.tabs[0].reveal, first, 'opening the same position requests a new reveal')
  const restored = sidePanelsFromSetting({
    a: { ...panels.a, tabs: [...panels.a.tabs, { kind: 'file', path: 'extra' }] }
  })
  assert.deepEqual(ids(restored.a), ids(panels.a))
  assert.deepEqual(restored.a.tabs[0], { id: 'file:file-0', kind: 'file', path: 'file-0', line: 5, endLine: 6 })
})

test('deleting a Session prunes its saved panel even without another tab action', () => {
  let saved = showPanelTool(showNewPanelTab({}, 'a'), 'b', 'changes')
  const source = {
    read: () => saved,
    save: (next) => {
      saved = next
    },
    subscribe: () => () => {}
  }
  const ids = new Set(['a', 'b'])
  const store = sidePanelStore(source, (id) => ids.has(id))
  ids.delete('a')
  store.prune()
  assert.deepEqual(Object.keys(saved), ['b'])
  ids.delete('b')
  store.prune()
  assert.deepEqual(saved, {})
})
