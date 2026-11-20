import type { ChangesState } from '@/components/changes-panel/changes-view'
import type { PanelToolView } from '@/components/side-panel/side-panel-view'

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
