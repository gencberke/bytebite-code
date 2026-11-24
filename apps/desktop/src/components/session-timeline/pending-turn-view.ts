// View types for the pending GEN-250 Turn designs (not approved). They describe presentation,
// not engine state, and sit beside `timeline-view.ts` so the approved types stay unchanged.
import type { FileChangeView, ToolCallKind, ToolCallView } from './timeline-view'

/** One file of a Turn's changes, as the folded changes line counts it. */
export type TurnChangedFileView = Pick<FileChangeView, 'path' | 'change' | 'additions' | 'deletions'>

/** A Turn's changes folded into one line ("Edited 3 files +41 −7"). No files: the line is absent. */
export type TurnChangesSummaryView = {
  files: TurnChangedFileView[]
}

/** A call as the proposed run sentence counts it. A created file is told apart from an edited one. */
export type CalmToolCallView = Pick<ToolCallView, 'status'> & {
  kind: ToolCallKind | 'create'
}

/** A file a tool wrote: created or edited, with its line counts. */
export type FileWriteView = {
  path: string
  change: 'created' | 'edited'
  additions: number
  deletions: number
  status: 'running' | 'succeeded' | 'failed'
}

/** An image the agent put in its reply: shown as a thumbnail in the reading column. */
export type ChatImageView = {
  src: string
  /** The alternative text the reply gave, or the file name. */
  alt: string
  /** The file name or path, shown in the expanded preview. */
  name: string
  /** Natural size, so the thumbnail reserves its space before the image loads. */
  width: number
  height: number
}
