import type { WorkspaceChangesSnapshot } from '../generated/contracts'

export type WorkspaceChangesState = {
  sessionId?: string
  pending: boolean
  // Scope of the published snapshot or error, including while a refresh is pending.
  countsOnly?: boolean
  snapshot?: WorkspaceChangesSnapshot
  error?: string
}

/** Current workspace reads of the selected Session's workspace. */
export interface WorkspaceChangesSource {
  read(): WorkspaceChangesState
  subscribe(listener: () => void): () => void
  open(sessionId?: string, showingChanges?: boolean): void
  refresh(): void
}
