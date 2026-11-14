import type { CommandReceipt, ModelSelection } from '../generated/contracts'

// Supported configuration inputs for the simulated source.
export type WorkOptions = {
  selection: ModelSelection
  runtimeMode: 'read-only' | 'workspace-write' | 'full-access'
  interactionMode: 'default' | 'plan'
}
export type WorkModes = Pick<WorkOptions, 'runtimeMode' | 'interactionMode'>
// Runtime modes on engine snapshots are opaque; the next mode may not be known.
export type WorkControlOptions = {
  selection: ModelSelection
  runtimeMode?: string
  interactionMode?: WorkModes['interactionMode']
}
export type QueuedWork = { id: string; text: string; options: WorkControlOptions & { runtimeMode: string } }
export type SessionWorkControl = {
  next: WorkControlOptions
  queue: QueuedWork[]
  appliedGuidance: string[]
  paused: boolean
  pausedReason?: string
  selectionReason?: string
  steer?: { text: string; status: 'submitting' | 'applied' | 'rejected' | 'uncertain'; reason?: string }
  canSteer: boolean
}
export type WorkControlState = { draft?: WorkModes; sessions: Record<string, SessionWorkControl> }
export interface WorkControlSource {
  read(): WorkControlState
  subscribe(listener: () => void): () => void
  configureDraft?(patch: Partial<WorkModes>, commandId: string): Promise<CommandReceipt>
  configure?(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt>
  enqueue(sessionId: string, text: string, commandId: string): Promise<CommandReceipt>
  remove(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
  resume(sessionId: string, commandId: string): Promise<CommandReceipt>
  steer?(sessionId: string, text: string, commandId: string): Promise<CommandReceipt>
  steerQueued?(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
}
