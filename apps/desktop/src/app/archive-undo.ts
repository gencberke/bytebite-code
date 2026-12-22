/** The Session the user just archived, while its archive can be taken back in one step. */
export type ArchivedJustNow = { sessionId: string; title: string; wasOpen: boolean; selectionGeneration: number }

/** Long enough to notice the row is gone and act; the archived list keeps Restore after it. */
export const undoOfferMs = 8_000

/**
 * The Undo offered after the user archives a Session. One is offered at a time, and it ends with its
 * time, with its use, or when the Session is restored or deleted elsewhere.
 */
export class ArchiveUndo {
  private state: ArchivedJustNow | undefined
  private timer?: ReturnType<typeof setTimeout>
  private readonly listeners = new Set<() => void>()

  read = () => this.state

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  offer(archived: ArchivedJustNow) {
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.set(undefined), undoOfferMs)
    this.set(archived)
  }

  /** Ends the offer and returns what it was for. */
  take(): ArchivedJustNow | undefined {
    const archived = this.state
    clearTimeout(this.timer)
    this.set(undefined)
    return archived
  }

  /** The Session is listed again or gone for good, so there is nothing to undo. */
  forget(sessionId: string) {
    if (this.state?.sessionId === sessionId) this.take()
  }

  close() {
    clearTimeout(this.timer)
  }

  private set(state: ArchivedJustNow | undefined) {
    if (this.state === state) return
    this.state = state
    for (const listener of this.listeners) listener()
  }
}
