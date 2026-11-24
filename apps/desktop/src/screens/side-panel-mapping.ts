import { workspaceChangesCounts } from './workspace-changes-mapping.ts'
import type { SidePanelSource } from '@/app-source/side-panel-source'
import type { WorkspaceChangesState } from '@/app-source/workspace-changes-source'
import type { SidePanels } from '@/components/side-panel/side-panels'
import type { PanelOpenItemView } from '@/components/side-panel/panel-tabs-view'
import type { SidePanelStore } from '@/components/side-panel/use-side-panel'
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
  if (state?.error || data?.kind === 'unavailable') return { ...item, summary: changesUnavailableSummary }
  const counts = workspaceChangesCounts(state)
  if (!counts) return { ...item, summary: changesLoadingSummary }
  const { files, additions, deletions } = counts
  return {
    ...item,
    summary: changedFilesSummary(files),
    counts: files && additions !== undefined && deletions !== undefined ? { additions, deletions } : undefined
  }
}

/** Saving drops the panels of Sessions that no longer exist. */
export function sidePanelStore(
  source: SidePanelSource,
  exists: (sessionId: string) => boolean
): SidePanelStore & { prune(): void } {
  const existing = (panels: SidePanels) => Object.fromEntries(Object.entries(panels).filter(([id]) => exists(id)))
  return {
    read: () => source.read(),
    subscribe: (listener) => source.subscribe(listener),
    save: (next) => source.save(existing(next)),
    prune() {
      const current = source.read()
      const next = existing(current)
      if (Object.keys(next).length !== Object.keys(current).length) source.save(next)
    }
  }
}
