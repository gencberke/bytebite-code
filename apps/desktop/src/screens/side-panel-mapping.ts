import type { SidePanelSource, StoredSidePanels } from '@/app-source/side-panel-source'
import type { ChangesState } from '@/components/changes-panel/changes-view'
import type { SidePanels } from '@/components/side-panel/side-panels'
import type { PanelToolView } from '@/components/side-panel/side-panel-view'
import type { SidePanelStore } from '@/components/side-panel/use-side-panel'

/**
 * The Changes entry of the side panel's tool list. It reads what the Changes panel would show:
 * the file count, with the line counts only when the panel would print them too.
 */
export function changesTool(state: ChangesState | undefined, workspace: boolean): PanelToolView {
  const tool: PanelToolView = {
    id: 'changes',
    title: 'Changes',
    description: workspace ? 'Uncommitted files in this workspace' : 'Files this session changed, by turn'
  }
  if (state?.kind === 'no-git') return { ...tool, summary: 'No Git' }
  if (state?.kind !== 'ready') return tool
  const files = new Set(state.files.map((file) => file.path)).size
  if (files === 0) return { ...tool, summary: 'No changes' }
  const complete = !workspace || (!state.truncated && state.files.every((file) => !file.availability))
  return {
    ...tool,
    summary: files === 1 ? '1 file' : `${files} files`,
    counts: complete
      ? {
          additions: state.files.reduce((sum, file) => sum + file.additions, 0),
          deletions: state.files.reduce((sum, file) => sum + file.deletions, 0)
        }
      : undefined
  }
}

/**
 * The stored panels as the side panel reads them: a tool the app no longer offers opens the tool
 * list instead. Saving drops the panels of Sessions that no longer exist.
 */
export function sidePanelStore(source: SidePanelSource, exists: (sessionId: string) => boolean): SidePanelStore {
  let raw: StoredSidePanels | undefined
  let panels: SidePanels = {}
  return {
    read() {
      const current = source.read()
      if (current !== raw) {
        raw = current
        panels = Object.fromEntries(
          Object.entries(current).map(([id, panel]) => [
            id,
            panel.tool === 'changes' ? { open: panel.open, tool: 'changes' as const } : { open: panel.open }
          ])
        )
      }
      return panels
    },
    subscribe: (listener) => source.subscribe(listener),
    save: (next) => source.save(Object.fromEntries(Object.entries(next).filter(([id]) => exists(id))))
  }
}
