import { useState } from 'react'
import type { PanelToolId } from './side-panel-view'
import {
  closeSidePanel,
  showPanelTool,
  showPanelTools,
  sidePanelOf,
  toggleSidePanel,
  togglePanelTool,
  type SidePanels
} from './side-panels'

/**
 * The side panel of the shown Session. Every Session keeps its own: leaving a Session with
 * Changes open and coming back shows Changes again.
 */
export function useSidePanel(sessionId: string | undefined, initial: SidePanels = {}) {
  const [panels, setPanels] = useState(initial)
  const panel = sessionId ? sidePanelOf(panels, sessionId) : undefined
  const act = (change: (panels: SidePanels, id: string) => SidePanels) => () => {
    if (sessionId) setPanels((current) => change(current, sessionId))
  }
  return {
    open: !!panel?.open,
    tool: panel?.open ? panel.tool : undefined,
    toggle: act(toggleSidePanel),
    close: act(closeSidePanel),
    showTools: act(showPanelTools),
    showTool: (tool: PanelToolId) => act((current, id) => showPanelTool(current, id, tool))(),
    toggleTool: (tool: PanelToolId) => act((current, id) => togglePanelTool(current, id, tool))()
  }
}
