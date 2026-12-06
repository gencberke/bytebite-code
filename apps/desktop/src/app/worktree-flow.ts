import type { WorktreeSource } from '../app-source/worktree-source'
import type { SessionDeletionPreview, WorktreeList } from '../generated/contracts'

/** A preview read for one Session, or why it could not be read. */
export type DeletionPreviewState =
  | { sessionId: string; status: 'loading' }
  | { sessionId: string; status: 'ready'; preview: SessionDeletionPreview }
  | { sessionId: string; status: 'failed'; error: string }

export type WorktreeFlowState = {
  /** The draft folder's linked worktrees, with the folder they were read for. */
  list?: { workspace: string; value: WorktreeList }
  deletion?: DeletionPreviewState
}

function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}

/**
 * The worktree reads behind New session's workspace menu and the delete dialog (GEN-74). A read
 * that a newer one replaced is dropped.
 */
export class WorktreeFlow {
  private state: WorktreeFlowState = {}
  private readonly listeners = new Set<() => void>()
  private readonly source: WorktreeSource | undefined
  private listRead = 0
  private previewRead = 0
  private closed = false

  constructor(source: WorktreeSource | undefined) {
    this.source = source
  }

  get available() {
    return this.source !== undefined
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  private update(patch: Partial<WorktreeFlowState>) {
    if (this.closed) return
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  /** Reads the draft folder's worktrees again, as the menu opens. */
  readWorktrees = (workspace: string) => {
    const source = this.source
    if (!source || this.closed) return
    const read = ++this.listRead
    source.read().then(
      (value) => {
        if (read === this.listRead) this.update({ list: { workspace, value } })
      },
      (error: unknown) => {
        if (read === this.listRead)
          this.update({
            list: { workspace, value: { worktrees: [], checkoutBranch: null, unavailable: errorText(error) } }
          })
      }
    )
  }

  /** Reads what deleting the Session would remove, as its delete dialog opens. */
  previewDeletion = (sessionId: string) => {
    const source = this.source
    if (!source || this.closed) return
    const read = ++this.previewRead
    this.update({ deletion: { sessionId, status: 'loading' } })
    source.previewDeletion(sessionId).then(
      (preview) => {
        if (read === this.previewRead) this.update({ deletion: { sessionId, status: 'ready', preview } })
      },
      (error: unknown) => {
        if (read === this.previewRead)
          this.update({ deletion: { sessionId, status: 'failed', error: errorText(error) } })
      }
    )
  }

  close() {
    this.closed = true
    this.listeners.clear()
  }
}
