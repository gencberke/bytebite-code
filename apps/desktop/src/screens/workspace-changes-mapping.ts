import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ChangesState } from '@/components/changes-panel/changes-view'

const labels = { staged: 'Staged', unstaged: 'Unstaged', untracked: 'New file', conflict: 'Conflict' }

export function workspaceChangesView(state: WorkspaceChangesState | undefined): ChangesState {
  if (!state || state.pending) return { kind: 'loading' }
  if (state.error) return { kind: 'error', message: state.error }
  const data = state.snapshot?.data
  if (!data) return { kind: 'loading' }
  if (data.kind === 'noGit') return { kind: 'no-git' }
  if (data.kind !== 'ready') return data
  return {
    kind: 'ready',
    truncated: data.truncated,
    files: data.files.map((file) => ({
      id: `${file.layer}:${file.path}`,
      path: file.path,
      layer: file.layer,
      layerLabel: labels[file.layer],
      change: file.change,
      additions: file.additions,
      deletions: file.deletions,
      hunks: [],
      patch: file.patch ?? undefined,
      previewMessage: file.message ?? undefined,
      availability: file.availability === 'ready' ? undefined : file.availability
    }))
  }
}
