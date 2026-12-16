import type { CommandReceipt, Question, QuestionAnswer, RequestStatus, TurnProgress } from '../generated/contracts'

export type { Question, QuestionAnswer } from '../generated/contracts'
export type QuestionRequest = {
  id: string
  sessionId: string
  turnId: string
  questions: Question[]
  answers: QuestionAnswer[]
  status: RequestStatus
  submitting: boolean
  uncertain: boolean
  /** The command's receipt was lost. Its original answers are kept for an explicit retry. */
  answerReceiptLost?: boolean
  canCancel: boolean
  /** The provider subagent or delegated child that asked, by name (GEN-68, GEN-69). */
  childTitle?: string
  /** The open Session that shows this question of its delegated child (GEN-69). */
  parentSessionId?: string
}
export type ConversationState = {
  progress: Record<string, TurnProgress>
  questions: QuestionRequest[]
}
export interface ConversationSource {
  read(): ConversationState
  subscribe(listener: () => void): () => void
  answer(requestId: string, answers: QuestionAnswer[], commandId: string): Promise<CommandReceipt>
  retryAnswer?(requestId: string): Promise<CommandReceipt>
  cancel?(requestId: string, commandId: string): Promise<CommandReceipt>
}
