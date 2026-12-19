// View types for the changes panel: the workspace's current uncommitted changes (D-43). Without
// Git there are none (D-8).
import type { FileChangeView } from '@/components/session-timeline/timeline-view'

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
  /** This platform cannot read changes yet: said as plainly as No Git, with nothing to retry. */
  | { kind: 'platform-unavailable'; message: string }

export type DiffCommentView = {
  path: string
  layer: string
  sectionIndex: number
  label: string
  diff: string
  comment: string
}
