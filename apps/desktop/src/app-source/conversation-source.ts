import type { CommandReceipt } from '../generated/contracts'

// Provisional until the conversation-control Rust contract lands. Real mode omits this source.
export type Question = {
  id: string
  header?: string
  prompt: string
  options: { id: string; label: string; description?: string }[]
  multiSelect: boolean
  allowFreeText: boolean
  optional: boolean
}
export type QuestionAnswer = { questionId: string; optionIds: string[]; text: string }
export type QuestionRequest = {
  id: string
  sessionId: string
  turnId: string
  questions: Question[]
  answers: QuestionAnswer[]
  status: 'pending' | 'resolved' | 'cancelled' | 'expired'
  submitting: boolean
  uncertain: boolean
  canCancel: boolean
}
export type WorkProgress = {
  phase: 'working' | 'finalizing' | 'settled' | 'unconfirmed'
  plan?: { text: string }
  tasks: { id: string; text: string; status: 'pending' | 'in-progress' | 'done' }[]
  usage: { inputTokens: number; outputTokens: number } | null
  context?: { usedTokens: number; windowTokens: number }
}
export type ConversationState = {
  progress: Record<string, WorkProgress>
  questions: QuestionRequest[]
}
export interface ConversationSource {
  read(): ConversationState
  subscribe(listener: () => void): () => void
  answer(requestId: string, answers: QuestionAnswer[], commandId: string): Promise<CommandReceipt>
  cancel(requestId: string, commandId: string): Promise<CommandReceipt>
}
