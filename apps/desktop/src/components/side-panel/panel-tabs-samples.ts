// Fixed data for the pending side panel tab fixtures (GEN-250).
import { workspaceFiles } from '@/components/changes-panel/changes-samples'
import type { PanelTabView } from './panel-tabs-view'

/**
 * Files whose line counts are all known. The tab, like the panel's summary bar, shows line
 * counts only when every file's are complete.
 */
export const countedFiles = workspaceFiles.filter((file) => !file.availability)
const additions = countedFiles.reduce((sum, file) => sum + file.additions, 0)
const deletions = countedFiles.reduce((sum, file) => sum + file.deletions, 0)

/** Changes with complete counts, Files, and two background tasks running. */
export const panelTabs: PanelTabView[] = [
  {
    id: 'changes',
    title: 'Changes',
    changes: { files: new Set(countedFiles.map((file) => file.path)).size, additions, deletions }
  },
  { id: 'files', title: 'Files' },
  { id: 'tasks', title: 'Background tasks', running: 2 }
]

/** A clean workspace and nothing running: the tabs carry only their names. */
export const quietPanelTabs: PanelTabView[] = [
  { id: 'changes', title: 'Changes', changes: { files: 0 } },
  { id: 'files', title: 'Files' },
  { id: 'tasks', title: 'Background tasks' }
]
