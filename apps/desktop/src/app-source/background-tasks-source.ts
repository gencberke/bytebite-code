import type { BackgroundTask, BackgroundTaskOutput, CommandReceipt } from '../generated/contracts'

export type BackgroundTasksState = {
  tasks: BackgroundTask[]
  loading: boolean
  error?: string
}

export type BackgroundTaskOutputState = BackgroundTaskOutput & {
  loading: boolean
  error?: string
}

export type BackgroundActivity = { hasAgent: boolean; commands: readonly string[] }
export type BackgroundSessions = ReadonlyMap<string, BackgroundActivity>

export interface BackgroundTasksSource {
  subscribe(listener: () => void): () => void
  backgroundTaskSessions(): BackgroundSessions
  /** Load the live tasks and the latest ended tasks for the selected Session. */
  select(sessionId?: string): void
  /** Includes historical headers loaded by either ensure method. */
  readSession(sessionId: string): BackgroundTasksState
  /** Load historical headers on demand. Concurrent calls for the same lookup share one read. */
  ensureForItem(sessionId: string, itemId: string): Promise<void>
  ensureForTask(sessionId: string, taskId: string): Promise<void>
  readOutput(sessionId: string, taskId: string): BackgroundTaskOutputState
  retryOutput(sessionId: string, taskId: string): void
  watchOutput(sessionId: string, taskId: string): () => void
  stopTask(sessionId: string, taskId: string, commandId: string): Promise<CommandReceipt>
  stopAllTasks(sessionId: string, commandId: string): Promise<CommandReceipt>
}
