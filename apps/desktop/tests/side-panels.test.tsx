import assert from 'node:assert/strict'
import test from 'node:test'
import {
  closeSidePanel,
  showPanelTool,
  showPanelTools,
  sidePanelOf,
  toggleSidePanel,
  togglePanelTool,
  type SidePanels
} from '../src/components/side-panel/side-panels'

test('each Session keeps its own side panel', () => {
  let panels: SidePanels = {}
  // The panel button opens Session A on the tool list; choosing Changes shows it.
  panels = toggleSidePanel(panels, 'a')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true })
  panels = showPanelTool(panels, 'a', 'changes')
  // Session B has its own panel, closed until its button opens it.
  assert.deepEqual(sidePanelOf(panels, 'b'), { open: false })
  panels = toggleSidePanel(panels, 'b')
  assert.deepEqual(sidePanelOf(panels, 'b'), { open: true })
  // Back on A, Changes is still there.
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true, tool: 'changes' })
})

test('closing keeps the tool for the next opening; back returns to the list', () => {
  let panels = showPanelTool({}, 'a', 'changes')
  panels = closeSidePanel(panels, 'a')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: false, tool: 'changes' })
  panels = toggleSidePanel(panels, 'a')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true, tool: 'changes' })
  panels = showPanelTools(panels, 'a')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true })
})

test("a tool's shortcut shows it, and closes the panel when it already shows it", () => {
  let panels = togglePanelTool({}, 'a', 'changes')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true, tool: 'changes' })
  panels = togglePanelTool(panels, 'a', 'changes')
  assert.equal(sidePanelOf(panels, 'a').open, false)
  // From the tool list, the shortcut goes straight to the tool.
  panels = togglePanelTool(toggleSidePanel({}, 'a'), 'a', 'changes')
  assert.deepEqual(sidePanelOf(panels, 'a'), { open: true, tool: 'changes' })
})
