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
export type MockWorkspaceState = {
  move?: WorkspaceMove
  titles: Record<string, 'pending' | 'generated' | 'fallback'>
}
export interface WorkspaceSource {
  readonly managedWorkspace: string
  /** The host explicitly seeded a plain workspace for a native fixture. */
  readonly fixtureFolder?: boolean
}

/** Simulates relocation and title progress for the isolated mock. */
export interface MockWorkspaceSource {
  workspaceUnavailableReason(workspace: string): string | undefined
  read(): MockWorkspaceState
  subscribe(listener: () => void): () => void
  preview(sessionId: string, target: { projectId: string } | { name: string }): Promise<void>
  resolve(path: string, choice: WorkspaceChoice): void
  confirm(): Promise<void>
  dismiss(): void
}
