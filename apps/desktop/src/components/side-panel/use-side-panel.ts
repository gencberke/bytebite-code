import { useState, useSyncExternalStore } from 'react'
import {
  canOpenFileTab,
  closePanelTab,
  closeSidePanel,
  movePanelTab,
  selectPanelTab,
  showFileTab,
  showNewPanelTab,
  showPanelTool,
  sidePanelOf,
  toggleSidePanel,
  togglePanelTool,
  type FileTabTarget,
  type PanelTool,
  type SidePanels
} from './side-panels'

export type SidePanelStore = {
  read(): SidePanels
  subscribe(listener: () => void): () => void
  save(panels: SidePanels): void
}

const unsubscribed = () => () => undefined

/** View state follows the selected Session, and survives restart when backed by a store. */
export function useSidePanel(
  sessionId: string | undefined,
  { store, initial = {}, onHide }: { store?: SidePanelStore; initial?: SidePanels; onHide?: () => void } = {}
) {
  const [limitedSession, setLimitedSession] = useState<string>()
  const [local, setLocal] = useState(initial)
  const stored = useSyncExternalStore(store?.subscribe ?? unsubscribed, () => (store ? store.read() : local))
  const panel = sidePanelOf(stored, sessionId ?? '')
  const act = (change: (panels: SidePanels, id: string) => SidePanels) => {
    if (!sessionId) return
    const current = store?.read() ?? local
    const next = change(current, sessionId)
    if (next === current) return
    if (sidePanelOf(current, sessionId).open && !sidePanelOf(next, sessionId).open) onHide?.()
    if (store) store.save(next)
    else setLocal(next)
  }
  return {
    ...panel,
    fileLimitReached: !!panel.fileLimitReached || (!!sessionId && limitedSession === sessionId),
    toggle: () => act(toggleSidePanel),
    close: () => act(closeSidePanel),
    showNew: () => act(showNewPanelTab),
    selectTab: (tabId: string) => act((current, id) => selectPanelTab(current, id, tabId)),
    closeTab: (tabId: string) => {
      setLimitedSession(undefined)
      act((current, id) => closePanelTab(current, id, tabId))
    },
    moveTab: (tabId: string, destinationId: string) =>
      act((current, id) => movePanelTab(current, id, tabId, destinationId)),
    showTool: (tool: PanelTool) => act((current, id) => showPanelTool(current, id, tool)),
    toggleTool: (tool: PanelTool) => act((current, id) => togglePanelTool(current, id, tool)),
    showFile: (target: FileTabTarget) => {
      const tabs = sidePanelOf(store?.read() ?? local, sessionId ?? '').tabs
      if (!canOpenFileTab(tabs, target.path)) {
        setLimitedSession(sessionId)
        return
      }
      setLimitedSession(undefined)
      act((current, id) => showFileTab(current, id, target))
    }
  }
}
