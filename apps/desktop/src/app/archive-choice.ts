import type { SessionArchiveSource } from '../app-source/session-archive-source'
import type { ArchiveDelegatedTasks, CommandReceipt, RunningDelegatedTask } from '../generated/contracts'

/** The choice in view: the Session whose archive met running delegated tasks, and those tasks. */
export type ArchiveChoiceState = {
  sessionId: string
  tasks: RunningDelegatedTask[]
  /** The engine's reason when the chosen archive was refused by something else that blocks it. */
  refusal?: string
}

/** Where focus goes when the choice closes; the screen that opens it knows the page. */
export type ArchiveChoiceFocus = {
  /** Back to the control that opened the menu with Archive. */
  opener?: () => void
  /** To a neighbouring Session once the archived one's row has gone. */
  neighbors?: () => void
}

function errorText(error: unknown) {
  return error instanceof Error ? error.message || String(error) : String(error)
}

/**
 * The choice Archive offers when the Session's delegated tasks still run (GEN-69, D-77): archive
 * when they end, stop them and archive, or cancel. It opens from the archive's typed refusal and
 * stays open with the reason when the choice itself is refused; Cancel sends nothing. A Session
 * that leaves the active list, archived or deleted, takes its choice with it.
 */
export class ArchiveChoice {
  private state: ArchiveChoiceState | undefined
  private readonly listeners = new Set<() => void>()
  /** Where focus goes when the choice closes: back to what opened it, or to a neighbouring row. */
  private focus?: ArchiveChoiceFocus
  /** The focus return the closed choice still owes, taken by its dialog as it goes. */
  private focusAfter?: () => void
  /** The choice sent and not yet answered, so a repeated press sends nothing. */
  private choosing = false
  private readonly source: () => SessionArchiveSource | undefined

  constructor(source: () => SessionArchiveSource | undefined) {
    this.source = source
  }

  read = () => this.state

  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  /** Opens the choice for a refused archive that named running delegated tasks. */
  open(sessionId: string, tasks: RunningDelegatedTask[], focus?: ArchiveChoiceFocus) {
    this.focus = focus
    this.focusAfter = undefined
    this.choosing = false
    this.publish({ sessionId, tasks })
  }

  /** Cancel: nothing is sent, the Session stays as it was and focus goes back to what opened it. */
  close = () => this.end(this.focus?.opener)

  /** The Session left the active list, so its choice no longer applies. */
  forget(sessionId: string) {
    if (this.state?.sessionId === sessionId) this.end(this.focus?.neighbors)
  }

  /** The dialog has gone: focus goes where the choice's end sends it. */
  returnFocus = () => {
    const focus = this.focusAfter
    this.focusAfter = undefined
    focus?.()
  }

  /** Sends the chosen archive; an accepted one closes the choice, a refused one says why in it. */
  choose = async (tasks: ArchiveDelegatedTasks) => {
    const choice = this.state
    const archive = this.source()
    if (!choice || !archive || this.choosing) return
    this.choosing = true
    let receipt: CommandReceipt | undefined
    let refusal: string | undefined
    try {
      receipt = await archive.archiveWithDelegatedTasks(choice.sessionId, tasks)
      if (!receipt.accepted) refusal = receipt.error ?? undefined
    } catch (error) {
      refusal = errorText(error)
    }
    // A choice closed or replaced meanwhile keeps its own state.
    if (this.state !== choice) return
    this.choosing = false
    if (receipt?.accepted) {
      const focus = this.focus
      // Stopped and archived, the Session's row leaves the sidebar: a neighbour takes focus. Archive
      // when they end archives at once when none runs any more by then, so focus goes back to what
      // opened the menu, and to a neighbour once the row has gone (sixth outside review).
      this.end(
        tasks === 'stopThem'
          ? focus?.neighbors
          : () => {
              focus?.opener?.()
              focus?.neighbors?.()
            }
      )
      return
    }
    this.publish({ ...choice, refusal: refusal ?? '' })
  }

  private end(focusAfter: (() => void) | undefined) {
    this.focus = undefined
    this.focusAfter = focusAfter
    this.choosing = false
    this.publish(undefined)
  }

  private publish(state: ArchiveChoiceState | undefined) {
    this.state = state
    for (const listener of this.listeners) listener()
  }
}
