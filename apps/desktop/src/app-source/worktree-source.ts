import type { SessionDeletionPreview, WorktreeList } from '../generated/contracts'

/** The New session draft's linked worktrees, and what deleting a Session would remove (GEN-74). */
export interface WorktreeSource {
  read(): Promise<WorktreeList>
  previewDeletion(sessionId: string): Promise<SessionDeletionPreview>
}
