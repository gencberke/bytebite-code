import { workspaceChangesCounts } from './workspace-changes-mapping.ts'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { PanelOpenItemView } from '@/components/side-panel/panel-tabs-view'
import {
  changedFilesSummary,
  changesLoadingSummary,
  changesToolWording,
  changesUnavailableSummary,
  noGitSummary
} from '../components/side-panel/panel-tool-wording.ts'

export function changesOpenItem(state: WorkspaceChangesState | undefined): PanelOpenItemView {
  const item = { id: 'changes', title: changesToolWording.title } as const
  const data = state?.snapshot?.data
  if (data?.kind === 'noGit') return { ...item, summary: noGitSummary }
  if (state?.error || data?.kind === 'unavailable' || data?.kind === 'platformUnavailable')
    return { ...item, summary: changesUnavailableSummary }
  const counts = workspaceChangesCounts(state)
  if (!counts) return { ...item, summary: changesLoadingSummary }
  const { files, additions, deletions } = counts
  return {
    ...item,
    summary: changedFilesSummary(files),
    counts: files && additions !== undefined && deletions !== undefined ? { additions, deletions } : undefined
  }
}
