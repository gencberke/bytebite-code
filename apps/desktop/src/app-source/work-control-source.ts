import type { CommandReceipt, ModelSelection } from '../generated/contracts'

// Provisional mock seam; real mode does not expose this source.
export type WorkOptions = {
  selection: ModelSelection
  runtimeMode: 'read-only' | 'workspace-write' | 'full-access'
  interactionMode: 'default' | 'plan'
}
export type WorkModes = Pick<WorkOptions, 'runtimeMode' | 'interactionMode'>
export type QueuedWork = { id: string; text: string; options: WorkOptions }
export type SessionWorkControl = {
  next: WorkOptions
  queue: QueuedWork[]
  appliedGuidance: string[]
  pausedReason?: string
  steer?: { text: string; status: 'submitting' | 'applied' | 'rejected' | 'uncertain'; reason?: string }
  canSteer: boolean
}
export type WorkControlState = { draft: WorkModes; sessions: Record<string, SessionWorkControl> }
export interface WorkControlSource {
  read(): WorkControlState
  subscribe(listener: () => void): () => void
  configureDraft(patch: Partial<WorkModes>, commandId: string): Promise<CommandReceipt>
  configure(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt>
  enqueue(sessionId: string, text: string, commandId: string): Promise<CommandReceipt>
  remove(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
  resume(sessionId: string, commandId: string): Promise<CommandReceipt>
  steer(sessionId: string, text: string, commandId: string): Promise<CommandReceipt>
  steerQueued(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
}
