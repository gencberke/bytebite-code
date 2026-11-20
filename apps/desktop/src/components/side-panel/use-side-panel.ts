import { useState, useSyncExternalStore } from 'react'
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

/** Where the panels are kept beyond this component, such as the engine's settings store. */
export type SidePanelStore = {
  read(): SidePanels
  subscribe(listener: () => void): () => void
  save(panels: SidePanels): void
}

const unsubscribed = () => () => undefined

/**
 * The side panel of the shown Session. Every Session keeps its own: leaving a Session with
 * Changes open and coming back shows Changes again. With a store the panels also survive a
 * restart, as T3 Code's right panel does; without one (fixtures) they live in this component.
 */
export function useSidePanel(
  sessionId: string | undefined,
  { store, initial = {} }: { store?: SidePanelStore; initial?: SidePanels } = {}
) {
  const [local, setLocal] = useState(initial)
  const stored = useSyncExternalStore(store?.subscribe ?? unsubscribed, () => (store ? store.read() : local))
  const panel = sessionId ? sidePanelOf(stored, sessionId) : undefined
  const act = (change: (panels: SidePanels, id: string) => SidePanels) => {
    if (!sessionId) return
    if (store) store.save(change(store.read(), sessionId))
    else setLocal((current) => change(current, sessionId))
  }
  return {
    open: !!panel?.open,
    tool: panel?.open ? panel.tool : undefined,
    toggle: () => act(toggleSidePanel),
    close: () => act(closeSidePanel),
    showTools: () => act(showPanelTools),
    showTool: (tool: PanelToolId) => act((current, id) => showPanelTool(current, id, tool)),
    toggleTool: (tool: PanelToolId) => act((current, id) => togglePanelTool(current, id, tool))
  }
}
