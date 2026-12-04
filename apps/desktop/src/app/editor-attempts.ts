import type { EditorAttempt, EditorOrigin, EditorSource, EditorTarget } from '../app-source/editor-source'
import type { EditorOpenRequest, EditorOpenResult } from '../generated/contracts'

/** Keep only the latest attempt for each Session, including its original request for Retry. */
export class EditorAttempts implements EditorSource {
  private readonly attempts = new Map<string, EditorAttempt>()
  private readonly listeners = new Set<() => void>()
  private closed = false
  private readonly launch: (request: EditorOpenRequest) => Promise<EditorOpenResult>
  private readonly describe?: (request: EditorOpenRequest) => Pick<EditorAttempt, 'editor' | 'displayPath'>

  constructor(launch: EditorAttempts['launch'], describe?: EditorAttempts['describe']) {
    this.launch = launch
    this.describe = describe
  }

  read = (sessionId: string) => this.attempts.get(sessionId)

  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  open = (sessionId: string, target: EditorTarget, origin?: EditorOrigin) => {
    if (this.closed) return
    const request = { path: target.path, line: target.line, column: target.column, sessionId }
    const pending: EditorAttempt = {
      ...this.describe?.(request),
      target: request,
      ...(origin ? { origin } : {}),
      status: 'pending'
    }
    this.set(sessionId, pending)
    void this.complete(pending)
  }

  private async complete(pending: EditorAttempt) {
    const { target } = pending
    let settled: EditorAttempt
    try {
      const result = await this.launch(target)
      settled = { ...pending, status: 'success', notice: result.notice ?? undefined }
    } catch (error) {
      const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''
      settled = { ...pending, status: 'error', error: message || 'The editor could not open this file.' }
    }
    if (!this.closed && this.attempts.get(target.sessionId) === pending) this.set(target.sessionId, settled)
  }

  retry = (sessionId: string) => {
    const attempt = this.attempts.get(sessionId)
    if (attempt?.status === 'error') this.open(sessionId, attempt.target, attempt.origin)
  }

  remove(sessionId: string) {
    if (this.attempts.delete(sessionId)) this.publish()
  }

  close() {
    this.closed = true
    this.attempts.clear()
    this.listeners.clear()
  }

  private set(sessionId: string, attempt: EditorAttempt) {
    this.attempts.set(sessionId, attempt)
    this.publish()
  }

  private publish() {
    for (const listener of this.listeners) listener()
  }
}
