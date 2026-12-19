/** Local-only, filtered snapshots. The host chooses the log files. */
export type DiagnosticsState = {
  status: 'closed' | 'loading' | 'ready' | 'error'
  path: string
  content: string
  warning?: string
  error?: string
}

export interface DiagnosticsSource {
  read(): DiagnosticsState
  subscribe(listener: () => void): () => void
  openProviderLogs?(): Promise<void>
  openLog(): void
  closeLog(): void
  retryLog(): void
}
