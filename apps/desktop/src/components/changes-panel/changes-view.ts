// View types for the changes panel: the workspace changes of a session, all together or by
// turn (C2), from its checkpoints. Without Git there are none (D-8).
import type { FileChangeView } from '@/components/session-timeline/timeline-view'

/** What the panel shows: all changes of the session, or one turn's. */
export type ChangeScopeView = {
  id: string
  /** "All changes", "Turn 3". */
  label: string
  /** "2:14 PM", "4 turns". */
  detail?: string
  /** A turn whose checkpoint the session can go back to (C3). */
  revertible?: boolean
}

export type ChangedFileView = FileChangeView & {
  id?: string
  layer?: string
  layerLabel?: string
  patch?: string
  previewMessage?: string
  /** The patch is too large to show without asking. */
  tooLarge?: boolean
  availability?: 'binary' | 'loading' | 'large' | 'conflict' | 'unsupported' | 'metadata'
}

export type ChangesState =
  | { kind: 'ready'; files: ChangedFileView[]; truncated?: boolean }
  | { kind: 'loading' }
  | { kind: 'error'; message: string }
  | { kind: 'no-git' }
  | { kind: 'unavailable'; message: string }
