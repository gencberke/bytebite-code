// Fixed data for the pending side panel tab fixtures (GEN-250).
import { workspaceFiles } from '@/components/changes-panel/changes-samples'
import { changedFilesSummary, changesToolWording } from './panel-tool-wording'
import type { PanelOpenItemView, PanelTabView } from './panel-tabs-view'

/** Files whose line counts are all known, as the Changes count row shows them. */
export const countedFiles = workspaceFiles.filter((file) => !file.availability)
const fileCount = new Set(countedFiles.map((file) => file.path)).size
const additions = countedFiles.reduce((sum, file) => sum + file.additions, 0)
const deletions = countedFiles.reduce((sum, file) => sum + file.deletions, 0)

export const changesTab: PanelTabView = {
  id: 'changes',
  kind: 'changes',
  title: changesToolWording.title,
  files: fileCount
}
export const filesTab: PanelTabView = { id: 'files', kind: 'files', title: 'Files' }
export const openTab: PanelTabView = { id: 'new', kind: 'new', title: 'New tab' }

export const fileTab = (path: string): PanelTabView => ({
  id: path,
  kind: 'file',
  title: path.slice(path.lastIndexOf('/') + 1),
  path
})

export const sidePanelsTab = fileTab('apps/desktop/src/components/side-panel/side-panels.ts')
export const readerTab = fileTab(
  'apps/desktop/src/components/session-timeline/background/output/tail/bounded-output-tail.ts'
)
export const specTab = fileTab('docs/specs/provider-runtime-lifetime.md')

/** Changes, Files and one opened file: the usual panel. */
export const usualTabs = [changesTab, filesTab, sidePanelsTab]
/** More open than fits at 480 px: names shorten, then the strip scrolls. */
export const manyTabs = [changesTab, filesTab, sidePanelsTab, readerTab, specTab, fileTab('apps/desktop/package.json')]

export const openItems: PanelOpenItemView[] = [
  { id: 'changes', title: 'Changes', summary: changedFilesSummary(fileCount), counts: { additions, deletions } },
  { id: 'files', title: 'Files', summary: 'bytebite-code' }
]

export const cleanOpenItems: PanelOpenItemView[] = [
  { id: 'changes', title: 'Changes', summary: changedFilesSummary(0) },
  { id: 'files', title: 'Files', summary: 'bytebite-code' }
]
