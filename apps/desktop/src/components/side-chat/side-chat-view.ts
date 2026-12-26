// Pending (GEN-374): what the Side chat proposal shows. Not engine state.
import type { QuoteView } from '@/components/composer/quote-editor'
import type {
  AssistantMessageView,
  ToolRunView,
  TurnBarView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'

/** What the user has not sent yet. It outlives hiding the panel, Stop and a failed answer. */
export type SideChatDraft = { text: string; quotes: QuoteView[] }

export type SideChatTurnView = {
  id: string
  user: UserMessageView
  bar: TurnBarView
  run?: ToolRunView
  reply?: AssistantMessageView
  /** Why the answer failed, in the provider's words. */
  failure?: string
}

export type SideChatView = {
  turns: SideChatTurnView[]
  /** When the first Send copied the main conversation. Absent until then. */
  copiedAtLabel?: string
}

/** A sent quote reads as a quotation above the question, in the bubble and in Copy. */
export function quotedMessage({ text, quotes }: SideChatDraft) {
  const passages = quotes.map(({ quote, comment }) =>
    [`> ${quote.replaceAll('\n', '\n> ')}`, comment].filter(Boolean).join('\n\n')
  )
  return [...passages, text.trim()].filter(Boolean).join('\n\n')
}
