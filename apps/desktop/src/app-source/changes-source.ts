// Provisional mock read model. These describe simulated workspace snapshots, not authorship.
export type ChangeScope = 'all' | string
export type ChangeLine = { kind: 'context' | 'added' | 'removed'; text: string; oldNumber?: number; newNumber?: number }
export type ChangeFile = {
  path: string
  previousPath?: string
  change: 'added' | 'modified' | 'deleted' | 'renamed'
  additions: number
  deletions: number
  hunks: ChangeLine[][]
  availability: 'ready' | 'large' | 'loading' | 'binary' | 'error'
}
export type TurnCapture = {
  turnId: string
  position: number
  status: 'capturing' | 'ready' | 'failed' | 'untracked'
  files: ChangeFile[]
}
export type ChangesData =
  { kind: 'no-git' } | { kind: 'loading' } | { kind: 'error'; message: string } | { kind: 'ready'; files: ChangeFile[] }
export type SessionChanges = {
  git: 'available' | 'unavailable' | 'initializing'
  baselinePosition: number | null
  selectedScope: ChangeScope
  turns: TurnCapture[]
  data: ChangesData
}
export type ChangesSourceState = { sessions: Record<string, SessionChanges> }
export interface ChangesSource {
  read(): ChangesSourceState
  subscribe(listener: () => void): () => void
  selectScope(sessionId: string, scope: ChangeScope): boolean
  loadLargeFile(sessionId: string, path: string): boolean
  retry(sessionId: string): boolean
  initializeGit(sessionId: string): boolean
}
