import type { FileRead } from '../app-source/workspace-files-source'

const inactivePreviewBytes = 10 * 1024 * 1024
export type BudgetedPreview = FileRead & { used: number; stale?: boolean }

// The window shares a limit and recency order, never file content. Ask each
// connected pane for its inactive bodies so a closed tab cannot be retained
// by a second cache. Metadata, including reading anchors, stays in the pane.
export class WorkspacePreviewBudget {
  private readonly panes = new Set<(inactive: BudgetedPreview[]) => void>()
  private clock = 0

  connect(collect: (inactive: BudgetedPreview[]) => void) {
    this.panes.add(collect)
    return () => this.panes.delete(collect)
  }

  touch() {
    return ++this.clock
  }

  trim() {
    const inactive: BudgetedPreview[] = []
    for (const collect of this.panes) collect(inactive)
    let remaining = inactivePreviewBytes
    // Prefer the verified body that a pending image response can reuse.
    // It still counts toward the same limit across every pane.
    const revalidating = (file: BudgetedPreview) => Number(file.pending && file.result?.content.kind === 'image')
    for (const file of inactive.sort((a, b) => revalidating(b) - revalidating(a) || b.used - a.used)) {
      const content = file.result?.content
      if (!content) continue
      const bytes =
        content.kind === 'image'
          ? 'blob' in content
            ? content.blob.size
            : content.dataBase64.length * 2
          : content.kind === 'textComplete' || content.kind === 'textWindow'
            ? content.text.length * 2
            : content.kind === 'table'
              ? content.rows.reduce((sum, row) => sum + row.reduce((n, cell) => n + 32 + cell.length * 2, 32), 0)
              : 0
      // An evicted image spends nothing. Older small previews can still fit.
      if (bytes <= remaining) remaining -= bytes
      else {
        file.result = undefined
        file.stale = true
      }
    }
  }
}
