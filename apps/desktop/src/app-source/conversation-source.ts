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
}
export type WorkProgress = {
  phase: 'working' | 'finalizing' | 'settled' | 'unconfirmed'
  plan?: { text: string }
  tasks: { id: string; text: string; status: 'pending' | 'in-progress' | 'done' }[]
  usage: { inputTokens: number; outputTokens: number } | null
  context?: { usedTokens: number; windowTokens: number }
}
export type ConversationState = {
  progress: Record<string, TurnProgress | WorkProgress>
  questions: QuestionRequest[]
}
export interface ConversationSource {
  read(): ConversationState
  subscribe(listener: () => void): () => void
  answer(requestId: string, answers: QuestionAnswer[], commandId: string): Promise<CommandReceipt>
  cancel?(requestId: string, commandId: string): Promise<CommandReceipt>
}
