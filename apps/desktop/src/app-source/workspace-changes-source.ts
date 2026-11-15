import type { WorkspaceChangesSnapshot } from '../generated/contracts'

export type WorkspaceChangesState = {
  sessionId?: string
  pending: boolean
  snapshot?: WorkspaceChangesSnapshot
  error?: string
}

/** Current workspace reads; independent of mock checkpoint/TurnCapture state. */
export interface WorkspaceChangesSource {
  read(): WorkspaceChangesState
  subscribe(listener: () => void): () => void
  open(sessionId?: string): void
  refresh(): void
}
