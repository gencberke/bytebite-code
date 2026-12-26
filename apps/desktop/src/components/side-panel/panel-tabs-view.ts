export type PanelTabView =
  | {
      id: 'changes'
      kind: 'changes'
      title: string
      /** Files changed now, once known. */ files?: number
      truncated?: boolean
    }
  | { id: 'files'; kind: 'files'; title: string }
  /** A file opened from the tree, a link in the conversation or Changes: named by its file name. */
  | { id: string; kind: 'file'; title: string; path: string }
  /** A subagent opened from a compact row in the parent Turn (GEN-308). */
  | { id: string; kind: 'subagent'; title: string }
  /** A disposable conversation beside its parent (GEN-374 preview). */
  | { id: 'side-chat'; kind: 'side-chat'; title: string }
  /** The page "+" opens, and the panel's only tab when nothing else is open. */
  | { id: 'new'; kind: 'new'; title: string }

/** What the Open page offers, with what each holds now. */
export type PanelOpenItemView = {
  id: 'changes' | 'files' | 'subagents'
  title: string
  /** "5 files", "No changes", the workspace's name. */
  summary: string
  detail?: string
  counts?: { additions: number; deletions: number }
}
