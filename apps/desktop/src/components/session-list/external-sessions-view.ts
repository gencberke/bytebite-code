import type { ProviderView } from './session-list-view'

export type ExternalConversation = {
  id: string
  title: string
  source?: string
  age: string
  /** Number of eligible messages in the source, including messages omitted from import. */
  messageCount: number
  omittedCount?: number
  readOnly?: boolean
  availability: 'available' | 'duplicate' | 'changed'
}

export type ExternalSessionsView = {
  project: string
  profile: string
  provider: ProviderView
  history:
    | { kind: 'recent'; conversations: readonly ExternalConversation[]; skippedCount?: number }
    | { kind: 'empty' }
    | { kind: 'loading' }
    | { kind: 'unavailable'; reason: string }
}

export type ExternalSessionsPreviewStep = 'review' | 'confirm' | 'confirmed'
