export type ReadDocumentRange = (
  sessionId: string,
  path: string,
  revision: string,
  offset: number,
  length: number
) => Promise<ArrayBuffer>

export type PreviewLocation = { revision: string; index: number; zoom: number; offset?: number }
export type DocumentView = {
  kind: 'preview'
  format: 'pdf' | 'docx' | 'pptx' | 'xlsx' | 'audio' | 'video'
  size: number
  location: PreviewLocation
}

/** A file's uncommitted state, as the Changes tab marks it. */
export type FileChangeMark = 'modified' | 'added' | 'deleted' | 'untracked'

/**
 * One visible row of the tree. The tree is a flat list of rows with a depth, the shape a
 * headless tree (ARIA tree, arrow keys, type-ahead, windowing) hands to its renderer.
 */
export type FileTreeRowView = {
  /** The path from the workspace root; unique. */
  id: string
  name: string
  /** 0 for the workspace's top level. */
  depth: number
  kind: 'folder' | 'file'
  /** Folders only. */
  expanded?: boolean
  /** Folders only: its children are being read, or could not be. */
  children?: 'loading' | 'error'
  /** Git ignores it: shown quieter, still openable. */
  ignored?: boolean
  /** A symlink or other entry the panel does not open: the reason, named in its tooltip. */
  unavailable?: string
  errorMessage?: string
  /**
   * A row for its folder's listing rather than an entry in it: more to load, more loading, or a
   * failed read (`name` is the message; a stale refresh sits first, a failed page last).
   */
  action?: { folder: string; kind: 'more' | 'loading' | 'error' }
  /** A failed read (`children: 'error'` or an error action): false when Retry cannot help. */
  retry?: boolean
  /** Files: uncommitted changes. Folders: true when something inside has changes. */
  change?: FileChangeMark | true
  selected?: boolean
  /** ARIA position in its folder, which windowing cannot infer from the DOM. */
  position: number
  siblings: number
}

export type FileTreeState =
  | { kind: 'ready'; rows: FileTreeRowView[] }
  | { kind: 'loading' }
  | { kind: 'empty' }
  | { kind: 'error'; message: string; retry: boolean }

/** The external editor named in Settings: "Open in VS Code". */
export type EditorName = 'VS Code' | 'Cursor' | 'default app'

export type FileLineView = { number: number; text: string; comment?: boolean }

export type FileViewerState =
  | DocumentView
  | { kind: 'table'; rows: string[][]; truncated: boolean }
  | {
      kind: 'text'
      lines: FileLineView[]
      /** The line or range the link pointed at. */
      highlight?: { from: number; to: number }
      /** Beyond the highlighting limit: shown as plain text around the asked line. */
      plain?: { from: number; to: number }
    }
  | { kind: 'markdown'; source: FileLineView[]; text: string; mode: 'source' | 'preview' }
  | {
      kind: 'complete'
      text: string
      total: number
      mode?: 'source' | 'preview'
      highlight?: { from: number; to: number }
    }
  /** `editor`: the file opens in the editor instead, offered beside the message. */
  | { kind: 'message'; message: string; retry?: boolean; editor?: boolean }
  | ({ kind: 'image'; detail: string } & ({ url: string } | { blob: Blob }))
  | { kind: 'loading' }
  | { kind: 'deleted' }
  | { kind: 'binary'; detail: string }
  | { kind: 'outside' }
  | { kind: 'error'; message: string }

export type FileViewerView = {
  canOpen?: boolean
  canToggleTable?: boolean
  /** From the workspace root, or absolute when outside it. */
  path: string
  state: FileViewerState
  wrap: boolean
  editor: EditorName
  notices?: string[]
}

export type FileCodePosition = {
  anchor?: { line: number; offset: number; left: number }
  reveal?: number
  remember(anchor: FileCodePosition['anchor'], reveal?: number): void
}
