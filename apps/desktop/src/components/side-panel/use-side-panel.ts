import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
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
  {
    store,
    scope,
    initial = {},
    onHide
  }: { store?: SidePanelStore; scope?: string; initial?: SidePanels; onHide?: () => void } = {}
) {
  const [limitedSession, setLimitedSession] = useState<string>()
  const [local, setLocal] = useState(initial)
  const stored = useSyncExternalStore(store?.subscribe ?? unsubscribed, () => (store ? store.read() : local))
  // A source owns its store and uses raw Session ids. In-memory panels and recent files can span computers.
  const sessionKey = JSON.stringify([scope, sessionId])
  const id = !sessionId || store || scope === undefined ? sessionId : sessionKey
  const panel = sidePanelOf(stored, id ?? '')
  const target = useMemo(() => ({ store, id, sessionKey }), [store, id, sessionKey])
  const latest = useRef<{ target: typeof target; local: SidePanels; onHide?: () => void } | undefined>(undefined)
  useLayoutEffect(() => {
    latest.current = { target, local, onHide }
    return () => {
      latest.current = undefined
    }
  }, [target, local, onHide])
  const act = useCallback(
    (change: (panels: SidePanels, id: string) => SidePanels) => {
      // A late file or panel action belongs only to the selection that created it.
      const view = latest.current
      const { id, store } = target
      if (!id || view?.target !== target) return
      const current = store?.read() ?? view.local
      const next = change(current, id)
      if (next === current) return
      if (sidePanelOf(current, id).open && !sidePanelOf(next, id).open) view.onHide?.()
      if (store) store.save(next)
      else {
        view.local = next
        setLocal(next)
      }
    },
    [target]
  )
  const toggle = useCallback(() => act(toggleSidePanel), [act])
  const close = useCallback(() => act(closeSidePanel), [act])
  const showNew = useCallback(() => act(showNewPanelTab), [act])
  const selectTab = useCallback((tabId: string) => act((current, id) => selectPanelTab(current, id, tabId)), [act])
  const closeTab = useCallback(
    (tabId: string) =>
      act((current, id) => {
        setLimitedSession(undefined)
        return closePanelTab(current, id, tabId)
      }),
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
    (file: FileTabTarget) =>
      act((current, id) => {
        if (!canOpenFileTab(sidePanelOf(current, id).tabs, file.path)) {
          // The refusal is explained inside the panel, so a closed panel opens to show it.
          setLimitedSession(sessionKey)
          return openSidePanel(current, id)
        }
        setLimitedSession(undefined)
        return showFileTab(current, id, file)
      }),
    [act, sessionKey]
  )
  return {
    ...panel,
    sessionKey,
    fileLimitReached: !!panel.fileLimitReached || limitedSession === sessionKey,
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
