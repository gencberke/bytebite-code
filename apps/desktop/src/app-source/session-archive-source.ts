import type { ArchiveDelegatedTasks, ArchivedSession, CommandReceipt } from '../generated/contracts'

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

export interface SessionArchiveSource extends ArchivedSessionsSource {
  /**
   * Archives a Session; a refusal arrives as the receipt's error, and nothing is interrupted. Running
   * delegated tasks also name themselves in the receipt's `archiveBlocker` (GEN-69).
   */
  archive(sessionId: string): Promise<CommandReceipt>
  /** Archives a Session whose delegated tasks run: once they end, or now by stopping them (GEN-69). */
  archiveWithDelegatedTasks(sessionId: string, tasks: ArchiveDelegatedTasks): Promise<CommandReceipt>
  /** Drops a request to archive the Session once its delegated tasks end; the Session stays. */
  cancelArchiveWait(sessionId: string): Promise<CommandReceipt>
  /** Restores a Session; the list and the receipt both record the outcome. */
  restore(sessionId: string): Promise<CommandReceipt>
}

export interface ArchivedSessionsSource {
  readArchived(): ArchivedSessionsState
  subscribeArchived(listener: () => void): () => void
  /** Reads the first page and follows membership changes until `closeArchived`. */
  openArchived(): void
  closeArchived(): void
  loadMoreArchived(): void
  retryArchived(): void
}

/**
 * The automatic archive or deletion period: whole days from 1 to 90, null for Off, undefined until read. A
 * refused or failed save shows the last saved period again, and the returned receipt says why.
 */
export interface InactivityArchiveSource {
  read(): number | null | undefined
  subscribe(listener: () => void): () => void
  choose(days: number | null): Promise<CommandReceipt>
}
