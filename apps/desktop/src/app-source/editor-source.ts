import type { EditorOpenRequest, EditorPreference } from '../generated/contracts'

export type EditorTarget = Omit<EditorOpenRequest, 'sessionId'>
/** Where the request was made, so its feedback shows there: the conversation, or the side panel's file viewer. */
export type EditorOrigin = 'conversation' | 'panel'
export type EditorAttempt = {
  target: EditorOpenRequest
  origin?: EditorOrigin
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
  open(sessionId: string, target: EditorTarget, origin?: EditorOrigin): void
  retry(sessionId: string): void
  remove(sessionId: string): void
  close(): void
}
