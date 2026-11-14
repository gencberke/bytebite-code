// Provisional mock log source; this is not access to an application log on disk.
export type DiagnosticsState = {
  status: 'closed' | 'loading' | 'ready' | 'error'
  path: string
  content: string
  error?: string
}

export interface DiagnosticsSource {
  read(): DiagnosticsState
  subscribe(listener: () => void): () => void
  openLog(): void
  closeLog(): void
  retryLog(): void
}
