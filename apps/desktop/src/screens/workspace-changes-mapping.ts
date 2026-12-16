import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { ChangesState } from '@/components/changes-panel/changes-view'
import { changeLayerLabels } from '../components/changes-panel/changes-wording.ts'

export function workspaceChangesView(state: WorkspaceChangesState | undefined): ChangesState {
  if (state?.countsOnly) return { kind: 'loading' }
  if (state?.error) return { kind: 'error', message: state.error }
  const data = state?.snapshot?.data
  if (!data) return { kind: 'loading' }
  if (data.kind === 'noGit') return { kind: 'no-git' }
  if (data.kind === 'platformUnavailable') return { kind: 'platform-unavailable', message: data.message }
  if (data.kind !== 'ready') return data
  return {
    kind: 'ready',
    truncated: data.truncated,
    files: data.files.map((file) => ({
      id: `${file.layer}:${file.path}`,
      path: file.path,
      layer: file.layer,
      layerLabel: changeLayerLabels[file.layer],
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

/** Count paths once across Git layers. Line totals require a complete read. */
export function workspaceChangesCounts(state: WorkspaceChangesState | undefined) {
  const data = state?.snapshot?.data
  if (data?.kind !== 'ready') return
  const files = new Set(data.files.map((file) => file.path)).size
  const complete = !data.truncated && data.files.every((file) => file.availability === 'ready')
  return {
    files,
    truncated: data.truncated,
    additions: complete ? data.files.reduce((sum, file) => sum + file.additions, 0) : undefined,
    deletions: complete ? data.files.reduce((sum, file) => sum + file.deletions, 0) : undefined
  }
}
