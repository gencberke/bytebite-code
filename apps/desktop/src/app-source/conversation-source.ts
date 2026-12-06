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
  canCancel: boolean
  /** The provider subagent that asked, by name (GEN-68). */
  childTitle?: string
}
export type ConversationState = {
  progress: Record<string, TurnProgress>
  questions: QuestionRequest[]
}
export interface ConversationSource {
  read(): ConversationState
  subscribe(listener: () => void): () => void
  answer(requestId: string, answers: QuestionAnswer[], commandId: string): Promise<CommandReceipt>
  cancel?(requestId: string, commandId: string): Promise<CommandReceipt>
}
