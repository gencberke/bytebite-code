// Provisional mock capability. This does not claim real provider or filesystem support.
export type RevertOperation = {
  phase: 'inspect' | 'backing-up' | 'restoring' | 'success' | 'unavailable'
  sessionId: string
  turnId: string
  position: number
  affectedPaths: string[]
  laterTurnCount: number
  queuedWorkCount: number
  mockBackupDestination: string
  notice: string
  reason?: string
}
export type RevertState = { operation?: RevertOperation }
export interface RevertSource {
  read(): RevertState
  subscribe(listener: () => void): () => void
  preview(sessionId: string, turnId: string): void
  cancel(): void
  confirm(): void
  dismiss(): void
}
