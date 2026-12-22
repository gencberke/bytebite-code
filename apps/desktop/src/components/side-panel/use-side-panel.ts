import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import {
  canOpenFileTab,
  closePanelTab,
  closeSidePanel,
  movePanelTab,
  openSidePanel,
  selectPanelTab,
  showFileTab,
  showNewPanelTab,
  showPanelTool,
  showSubagentTab,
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
  const latest = useRef({ sessionId, store, local, onHide })
  latest.current = { sessionId, store, local, onHide }
  const act = useCallback((change: (panels: SidePanels, id: string) => SidePanels) => {
    const { sessionId: id, store: currentStore, local: currentLocal, onHide: hide } = latest.current
    if (!id) return
    const current = currentStore?.read() ?? currentLocal
    const next = change(current, id)
    if (next === current) return
    if (sidePanelOf(current, id).open && !sidePanelOf(next, id).open) hide?.()
    if (currentStore) currentStore.save(next)
    else {
      latest.current.local = next
      setLocal(next)
    }
  }, [])
  const toggle = useCallback(() => act(toggleSidePanel), [act])
  const close = useCallback(() => act(closeSidePanel), [act])
  const showNew = useCallback(() => act(showNewPanelTab), [act])
  const selectTab = useCallback((tabId: string) => act((current, id) => selectPanelTab(current, id, tabId)), [act])
  const closeTab = useCallback(
    (tabId: string) => {
      setLimitedSession(undefined)
      act((current, id) => closePanelTab(current, id, tabId))
    },
    [act]
  )
  const moveTab = useCallback(
    (tabId: string, destinationId: string) => act((current, id) => movePanelTab(current, id, tabId, destinationId)),
    [act]
  )
  const showTool = useCallback((tool: PanelTool) => act((current, id) => showPanelTool(current, id, tool)), [act])
  const toggleTool = useCallback((tool: PanelTool) => act((current, id) => togglePanelTool(current, id, tool)), [act])
  const showSubagent = useCallback(
    (childId?: string) => act((current, id) => showSubagentTab(current, id, childId)),
    [act]
  )
  const showFile = useCallback(
    (target: FileTabTarget) => {
      const { sessionId: id, store: currentStore, local: currentLocal } = latest.current
      const tabs = sidePanelOf(currentStore?.read() ?? currentLocal, id ?? '').tabs
      if (!canOpenFileTab(tabs, target.path)) {
        // The refusal is explained inside the panel, so a closed panel opens to show it.
        setLimitedSession(id)
        act(openSidePanel)
        return
      }
      setLimitedSession(undefined)
      act((current, currentId) => showFileTab(current, currentId, target))
    },
    [act]
  )
  return {
    ...panel,
    fileLimitReached: !!panel.fileLimitReached || (!!sessionId && limitedSession === sessionId),
    toggle,
    close,
    showNew,
    selectTab,
    closeTab,
    moveTab,
    showTool,
    toggleTool,
    showSubagent,
    showFile
  }
}

const visited = new Map<string, Map<string, boolean>>()

/** Keep opened files across panel remounts, excluding temporary previews. */
export function useRecentFiles(session: string, file?: FileTabTarget) {
  const path = file?.path
  const deleted = !!file?.deleted
  useEffect(() => {
    if (!path) return
    const recent = new Map(visited.get(session))
    recent.delete(path)
    recent.set(path, deleted)
    if (recent.size > 10) recent.delete(recent.keys().next().value!)
    visited.delete(session)
    visited.set(session, recent)
    if (visited.size > 50) visited.delete(visited.keys().next().value!)
  }, [session, path, deleted])
  return Array.from(visited.get(session)?.entries() ?? []).reverse()
}
