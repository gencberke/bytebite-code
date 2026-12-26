import type { WorkspaceDirectoryPage, WorkspaceFileRead } from '../generated/contracts'

export type MarkdownMode = 'source' | 'preview'
export type FileTarget = { path: string; line?: number; endLine?: number; reveal?: number; deleted?: boolean }
export type VisibleWorkspaceFiles =
  { sessionId: string; kind: 'files' } | ({ sessionId: string; kind: 'file' } & FileTarget)

export type DirectoryRead = {
  page?: WorkspaceDirectoryPage
  pending: boolean
  error?: WorkspaceDirectoryPage['outcome']
  retryMore?: boolean
}
export type ReadingAnchor = { line: number; offset: number; left: number }
type FileImage = Extract<WorkspaceFileRead['content'], { kind: 'image' }>
type BinaryImage = Omit<FileImage, 'dataBase64'> & { blob: Blob }

export type WorkspaceFilePreview = Omit<WorkspaceFileRead, 'content'> & {
  content: WorkspaceFileRead['content'] | BinaryImage
}

export type FileRead = {
  result?: WorkspaceFilePreview
  pending: boolean
  /** A Git deletion: the tab shows the deleted state. */
  deleted?: boolean
  /** Read before and missing now, with no Git deletion to say why (a branch switch can remove it). */
  absent?: boolean
  failed?: boolean
  wrap: boolean
  mode: MarkdownMode
  anchor?: ReadingAnchor
  /** Small, revision-bound reading state survives unmounting. No decoded content. */
  location?: { revision: string; index: number; zoom: number }
  tableSource?: boolean
  handledReveal?: number
  positionedReveal?: number
}

export type WorkspaceChatImage = { src: string; name: string; width: number; height: number }

export interface WorkspaceFilesSource {
  subscribe(listener: () => void): () => void
  version(): number
  tree(sessionId: string): {
    workspace?: string
    unavailable?: boolean
    folders: ReadonlyMap<string, DirectoryRead>
    expanded: ReadonlySet<string>
    selected?: string
    scrollTop: number
    search?: string
  }
  file(sessionId: string, path: string): FileRead | undefined
  /** Stable until the workspace or retry eligibility of its chat images changes. */
  chatImageScope(sessionId: string): object | undefined
  chatImage(sessionId: string, path: string): WorkspaceChatImage | undefined
  loadChatImage(sessionId: string, path: string): void
  setVisible(target?: VisibleWorkspaceFiles): void
  invalidateSession(sessionId: string): void
  refreshFiles(sessionId: string): void
  refreshFile(sessionId: string, path: string): void
  toggleFolder(sessionId: string, path: string): void
  collapseFolders(sessionId: string): void
  loadMore(sessionId: string, path: string): void
  refreshFolder(sessionId: string, path: string): void
  selectPath(sessionId: string, path: string): void
  rememberTreeScroll(sessionId: string, top: number): void
  rememberTreeSearch(sessionId: string, query: string): void
  setWrap(sessionId: string, path: string, wrap: boolean): void
  setTableSource(sessionId: string, path: string, source: boolean): void
  setMode(sessionId: string, path: string, mode: MarkdownMode): void
  rememberFilePosition(sessionId: string, path: string, anchor: ReadingAnchor | undefined, reveal?: number): void
}
