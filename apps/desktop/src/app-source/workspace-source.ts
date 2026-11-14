export type WorkspaceChoice = 'keep-destination' | 'use-session'
export type WorkspaceMove = {
  sessionId: string
  title: string
  source: string
  destination: string
  projectId?: string
  newProjectName?: string
  phase: 'preview' | 'moving' | 'moved' | 'failed'
  files: Array<{ path: string; conflict: boolean; choice?: WorkspaceChoice }>
  error?: string
  blockedReason?: string
}
export type WorkspaceState = {
  move?: WorkspaceMove
  titles: Record<string, 'pending' | 'generated' | 'fallback'>
}
export interface WorkspaceSource {
  readonly managedLaunch: true
  readonly managedWorkspace: string
  workspaceUnavailableReason(workspace: string): string | undefined
  read(): WorkspaceState
  subscribe(listener: () => void): () => void
  preview(sessionId: string, target: { projectId: string } | { name: string }): Promise<void>
  resolve(path: string, choice: WorkspaceChoice): void
  confirm(): Promise<void>
  dismiss(): void
}
