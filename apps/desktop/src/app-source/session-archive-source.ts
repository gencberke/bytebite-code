import type { ArchivedSession, CommandReceipt } from '../generated/contracts'

/**
 * The archived Sessions the window has read, newest archived first (GEN-45). It reads while open,
 * follows membership changes from the engine and keeps its own read and restore failures.
 */
export type ArchivedSessionsState = {
  status: 'closed' | 'loading' | 'ready' | 'error'
  sessions: ArchivedSession[]
  /** More archived Sessions follow the ones read. */
  hasMore: boolean
  loadingMore: boolean
  /** Why the list, or its next page, could not be read. */
  error?: string
  /** Sessions whose Restore is in flight. */
  restoring: ReadonlySet<string>
  /** Why a Session's Restore failed, by Session id. */
  restoreErrors: Readonly<Record<string, string>>
}

export interface SessionArchiveSource {
  /** Archives a Session; a refusal arrives as the receipt's error, and nothing is interrupted. */
  archive(sessionId: string): Promise<CommandReceipt>
  /** Restores a Session; the list and the receipt both record the outcome. */
  restore(sessionId: string): Promise<CommandReceipt>
  readArchived(): ArchivedSessionsState
  /** Tells about changes to the list and to the count. */
  subscribeArchived(listener: () => void): () => void
  /**
   * Reads the first page and follows membership changes until `closeArchived`. Each open needs its
   * close: Settings and the sidebar may hold the list at once.
   */
  openArchived(): void
  closeArchived(): void
  /** How many Sessions are archived; undefined until read, and kept while a reread fails. */
  readArchivedCount(): number | undefined
  /** Reads the count and keeps it current while held (archive, restore, delete); returns the release. */
  watchArchivedCount(): () => void
  loadMoreArchived(): void
  retryArchived(): void
}

/**
 * The automatic archive period: whole days from 1 to 90, null for Off, undefined until read. A
 * refused or failed save shows the last saved period again, and the returned receipt says why.
 */
export interface InactivityArchiveSource {
  read(): number | null | undefined
  subscribe(listener: () => void): () => void
  choose(days: number | null): Promise<CommandReceipt>
}
