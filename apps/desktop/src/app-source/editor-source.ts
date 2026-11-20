import type { EditorOpenRequest, EditorPreference } from '../generated/contracts'

export type EditorTarget = Omit<EditorOpenRequest, 'sessionId'>
export type EditorAttempt = {
  target: EditorOpenRequest
  status: 'pending' | 'success' | 'error'
  editor?: EditorPreference
  displayPath?: string
  notice?: string
  error?: string
}

/** Opening files follows the saved Session, independently of draft attachments. */
export interface EditorSource {
  read(sessionId: string): EditorAttempt | undefined
  subscribe(listener: () => void): () => void
  open(sessionId: string, target: EditorTarget): void
  retry(sessionId: string): void
  remove(sessionId: string): void
  close(): void
}
