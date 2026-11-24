/**
 * Pending design (GEN-250, D-62): the side panel as tabs of what is open in it, after T3 Code's
 * per-thread panel tabs and the Codex app's panel (owner reference, 2026-11-24). Each Session
 * keeps its own tabs and the one it showed last, as it keeps its tool today.
 */
export type PanelTabView =
  | { id: 'changes'; kind: 'changes'; title: string; /** Files changed now, once known. */ files?: number }
  | { id: 'files'; kind: 'files'; title: string }
  /** A file opened from the tree, a link in the conversation or Changes: named by its file name. */
  | { id: string; kind: 'file'; title: string; path: string }
  /** The page "+" opens, and the panel's only tab when nothing else is open. */
  | { id: 'open'; kind: 'open'; title: string }

/** What the Open page offers, with what each holds now. */
export type PanelOpenItemView = {
  id: 'changes' | 'files'
  title: string
  /** "5 files", "No changes", the workspace's name. */
  summary: string
  counts?: { additions: number; deletions: number }
}
