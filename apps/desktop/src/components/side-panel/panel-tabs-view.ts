/**
 * Pending design (GEN-250, D-62): the side panel as tabs. Each Session keeps its own panel and
 * the tab it showed last, as it keeps its tool today.
 */
export type PanelTabId = 'changes' | 'files' | 'tasks'

export type PanelTabView = {
  id: PanelTabId
  title: string
  /** Changes: what the workspace holds now, once it is known. Line counts only when they are complete. */
  changes?: { files: number; additions?: number; deletions?: number }
  /** Background tasks: how many run now. Zero or absent shows nothing. */
  running?: number
}
