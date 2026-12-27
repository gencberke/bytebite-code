import type {
  ProjectView,
  ProviderView,
  SessionDevice,
  SessionState
} from '@/components/session-list/session-list-view'

/** A character range inside a text, for highlighting a match. */
export type MatchRange = { start: number; end: number }

export type SessionResultView = {
  /** The computer that owns this Session; two computers can have the same Session id. */
  environmentId: string
  sessionId: string
  title: string
  /** Where the query matched the title. Empty for recent sessions. */
  titleMatches: MatchRange[]
  provider: ProviderView
  project: ProjectView
  state: SessionState
  timeLabel: string
  /** Named when the palette searches more than one computer. */
  device?: SessionDevice
}

export type MessageResultView = {
  /** The computer that owns this Session; two computers can have the same Session id. */
  environmentId: string
  /** Identifies the message, so opening the result scrolls to it. */
  messageId: string
  sessionId: string
  sessionTitle: string
  project: ProjectView
  author: 'user' | 'assistant'
  /** A short excerpt around the match, already cut by the engine. */
  snippet: string
  snippetMatches: MatchRange[]
  timeLabel: string
  /** Named when the palette searches more than one computer. */
  device?: SessionDevice
}

/** What the palette shows. With an empty query only `recent` is filled. */
export type SessionSearchResultsView =
  | { kind: 'recent'; sessions: SessionResultView[]; unavailable?: string[] }
  | { kind: 'searching' }
  | { kind: 'error'; retry(): void }
  | {
      kind: 'results'
      sessions: SessionResultView[]
      messages: MessageResultView[]
      partial?: boolean
      unavailable?: string[]
    }
