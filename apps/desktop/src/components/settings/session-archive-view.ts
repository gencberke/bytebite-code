/** The automatic archive period: whole days, or null for Off. */
export type AutomaticArchiveView = { days: number | null; deleteDays: number | null }

export type ArchivedSessionRowView = {
  id: string
  threadId?: string
  title: string
  /** Absent for a Session without a Project. */
  projectName?: string
  /** When it was archived, already worded. */
  archivedLabel: string
  restoring: boolean
  /** Why its last Restore failed. */
  restoreError?: string
}

/** Settings → General's archived list (GEN-45): newest archived first, read in pages. */
export type ArchivedSessionsView =
  | { status: 'loading' }
  | { status: 'error'; error: string }
  | {
      status: 'ready'
      rows: ArchivedSessionRowView[]
      hasMore: boolean
      loadingMore: boolean
      /** Why the next page, or a reread after a change, could not be read. */
      error?: string
    }
