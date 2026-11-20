/** Each Session's side panel as the settings store keeps it, by Session id. */
export type StoredSidePanels = Record<string, { open: boolean; tool?: string }>

/**
 * Side panels kept across restarts, as T3 Code keeps its right panel per thread (owner choice
 * 2026-11-20). Saving is best effort: the panels are view state, so a failed save leaves the
 * window as the user set it and the next save tries again.
 */
export interface SidePanelSource {
  read(): StoredSidePanels
  subscribe(listener: () => void): () => void
  save(panels: StoredSidePanels): void
}

/** Reads a stored value leniently: an entry that does not decode is dropped. */
export function sidePanelsFromSetting(value: unknown): StoredSidePanels {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
  const panels: StoredSidePanels = {}
  for (const [id, entry] of Object.entries(value)) {
    if (!entry || typeof entry !== 'object' || Array.isArray(entry)) continue
    const { open, tool } = entry as Record<string, unknown>
    if (typeof open !== 'boolean') continue
    panels[id] = typeof tool === 'string' ? { open, tool } : { open }
  }
  return panels
}
