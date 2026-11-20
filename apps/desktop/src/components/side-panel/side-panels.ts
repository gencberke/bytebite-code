import type { PanelToolId } from './side-panel-view'

/** One Session's side panel: whether it is open, and the tool it shows (none: the tool list). */
export type SidePanel = { open: boolean; tool?: PanelToolId }

/** Each Session's side panel, by Session id. View state: a restart opens every panel closed. */
export type SidePanels = Record<string, SidePanel>

const closed: SidePanel = { open: false }

export const sidePanelOf = (panels: SidePanels, sessionId: string) => panels[sessionId] ?? closed

const set = (panels: SidePanels, sessionId: string, panel: SidePanel): SidePanels => ({ ...panels, [sessionId]: panel })

/** The panel button: opens on the tool the Session showed last, or on the tool list. */
export function toggleSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  return set(panels, sessionId, { ...panel, open: !panel.open })
}

export function closeSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  return set(panels, sessionId, { ...sidePanelOf(panels, sessionId), open: false })
}

export function showPanelTool(panels: SidePanels, sessionId: string, tool: PanelToolId): SidePanels {
  return set(panels, sessionId, { open: true, tool })
}

/** Back from a tool to the tool list. */
export function showPanelTools(panels: SidePanels, sessionId: string): SidePanels {
  return set(panels, sessionId, { open: true })
}

/** A tool's own shortcut: shows the tool, or closes the panel when it already shows it. */
export function togglePanelTool(panels: SidePanels, sessionId: string, tool: PanelToolId): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  return panel.open && panel.tool === tool ? closeSidePanel(panels, sessionId) : showPanelTool(panels, sessionId, tool)
}
