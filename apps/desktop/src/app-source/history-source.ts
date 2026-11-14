import type { CommandReceipt } from '../generated/contracts'

// Provisional mock capability; real paging and recovery contracts remain draft.
export type HistoryRecovery = {
  turnId: string
  reason: string
  canContinue: boolean
  autoContinueAt?: number
}
export type HistorySession = {
  firstVisiblePosition: number
  loading: boolean
  error?: string
  recovery?: HistoryRecovery
}
export type HistoryState = { sessions: Record<string, HistorySession>; autoContinue: boolean }
export interface HistorySource {
  read(): HistoryState
  subscribe(listener: () => void): () => void
  loadOlder(sessionId: string): void
  continue(sessionId: string, commandId: string): Promise<CommandReceipt>
  cancelContinuation(sessionId: string, commandId: string): Promise<CommandReceipt>
}
