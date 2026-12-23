import type { SessionState } from './session-list-view'

export type TurnExcerpt = { prompt?: string; reply?: string; model?: string }

export type SessionPreviewView = {
  /** Render the pending design with an already hovered row. */
  defaultOpen?: boolean
  id: string
  state: SessionState
  model: string
  lastActivityAtMs: number
  turnStartedAtMs?: number
  read: (id: string, signal: AbortSignal) => Promise<TurnExcerpt>
}
