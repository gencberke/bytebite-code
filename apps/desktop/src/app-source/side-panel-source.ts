import {
  canOpenFileTab,
  showPanelTool,
  closePanelTab,
  fileTabId,
  newPanelTab,
  type SidePanels,
  type SidePanelTab
} from '../components/side-panel/side-panels.ts'

/** Each Session's side panel as the settings store keeps it, by Session id. */
export type StoredSidePanels = SidePanels

/**
 * Side panels kept across restarts. Saving is best effort: a failed save leaves the
 * window as the user set it and the next save tries again.
 */
export interface SidePanelSource {
  read(): StoredSidePanels
  subscribe(listener: () => void): () => void
  save(panels: StoredSidePanels): void
}

export function setSideChatTab(panels: SidePanelSource, parent: string, open: boolean) {
  panels.save((open ? showPanelTool : closePanelTab)(panels.read(), parent, 'side-chat'))
}

function record(value: unknown): Record<string, unknown> | undefined {
  if (value && typeof value === 'object' && !Array.isArray(value)) return value as Record<string, unknown>
}

function position(value: unknown): number | undefined {
  if (typeof value === 'number' && Number.isSafeInteger(value) && value > 0) return value
}

function tabFromSetting(value: unknown): SidePanelTab | undefined {
  const tab = record(value)
  if (!tab) return
  const { kind, path } = tab
  if (kind === 'new') return newPanelTab
  if (kind === 'changes' || kind === 'files') return { id: kind, kind }
  // The Subagents tab reopens on its list; the child it showed is this run's.
  if (kind === 'side-chat') return { id: kind, kind }
  if (kind === 'subagents') return { id: kind, kind }
  if (
    kind !== 'file' ||
    typeof path !== 'string' ||
    !path ||
    tab.transient === true ||
    path.startsWith('/') ||
    path.startsWith('\\\\') ||
    path.includes('://') ||
    path.includes('\0') ||
    path.split('/').includes('..')
  )
    return
  const line = position(tab.line)
  const endLine = position(tab.endLine)
  const column = position(tab.column)
  return {
    id: fileTabId(path),
    kind,
    path,
    ...(line === undefined ? {} : { line }),
    ...(line !== undefined && column !== undefined ? { column } : {}),
    ...(line !== undefined && endLine !== undefined && endLine >= line ? { endLine } : {})
  }
}

/** Migrate legacy tools and restore the transient Open page only when it was current or needed. */
export function sidePanelsFromSetting(value: unknown): StoredSidePanels {
  const entries = Object.entries(record(value) ?? {})
  return Object.fromEntries(
    entries.flatMap(([id, value]) => {
      const entry = record(value)
      if (!entry || typeof entry.open !== 'boolean') return []
      const { open, activeTabId, tool } = entry
      const saved: unknown[] = Array.isArray(entry.tabs) ? entry.tabs : [{ kind: tool === 'changes' ? tool : 'new' }]
      const tabs: SidePanelTab[] = []
      const ids = new Set<string>()
      for (const value of saved) {
        const tab = tabFromSetting(value)
        if (!tab || ids.has(tab.id) || (tab.kind === 'file' && !canOpenFileTab(tabs, tab.path))) continue
        tabs.push(tab)
        ids.add(tab.id)
      }
      const restored = ids.size > 1 && activeTabId !== 'new' ? tabs.filter((tab) => tab.kind !== 'new') : tabs
      if (!restored.length) restored.push(newPanelTab)
      const current = restored.find((tab) => tab.id === activeTabId) ?? restored[0] ?? newPanelTab
      return [[id, { open, tabs: restored, activeTabId: current.id }]]
    })
  )
}
