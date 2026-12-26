// Presentation and draft state for Side chat.
import type {
  AssistantMessageView,
  ToolRunView,
  TurnBarView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'

export { quotedMessage, type SideChatDraft } from '@/lib/side-chat-draft'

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
