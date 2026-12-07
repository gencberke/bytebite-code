// View types for archiving a parent Session whose delegated tasks still run (GEN-69, D-77). They
// describe what the choice shows, not engine state: the screen maps the running tasks and the
// engine's refusal onto them.
import type { ProviderView } from './session-list-view'

/** One running delegated task, as the choice names it. */
export type DelegatedArchiveTaskView = {
  id: string
  /** The task's title, as its child entry shows it. */
  title: string
  /** The child Session's provider, which may differ from the parent's. */
  provider: ProviderView
  /** Time since it started, ticking ("2m 15s"). */
  elapsedLabel?: string
}

/** The choice offered when Archive meets running delegated tasks. */
export type DelegatedArchiveView = {
  sessionTitle: string
  tasks: readonly DelegatedArchiveTaskView[]
  /** An archive already waits for the tasks to end: Archive in the Session menu offers the same choice again. */
  waiting?: boolean
  /** The engine's reason, when the chosen action was refused by something else that blocks archive. */
  refusal?: string
}

/**
 * A Session the user asked to archive once its delegated tasks end. `waiting` while it waits;
 * `ended` once the request ended without an archive, with the reason worded for the reader.
 */
export type ArchiveWaitView = { state: 'waiting'; taskCount: number } | { state: 'ended'; reason: string }
