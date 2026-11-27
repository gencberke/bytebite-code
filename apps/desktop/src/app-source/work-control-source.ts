import type { CommandReceipt, MessageAttachment, ModelSelection, WorkModeCatalog } from '../generated/contracts'

// Supported configuration inputs; each provider supplies its allowed mode catalog.
export type WorkOptions = {
  selection: ModelSelection
  runtimeMode: string
  interactionMode: 'default' | 'plan'
}
export type WorkModes = Pick<WorkOptions, 'runtimeMode' | 'interactionMode'>
// Runtime modes on engine snapshots are opaque; the next mode may not be known.
export type WorkControlOptions = {
  selection: ModelSelection
  runtimeMode?: string
  interactionMode?: WorkModes['interactionMode']
}
export type QueuedWork = {
  backgroundTaskId?: string
  id: string
  text: string
  options: WorkControlOptions & { runtimeMode: string }
  attachments?: MessageAttachment[]
}
export type SessionWorkControl = {
  catalog?: WorkModeCatalog
  next: WorkControlOptions
  queue: QueuedWork[]
  appliedGuidance: string[]
  paused: boolean
  pausedReason?: string
  selectionReason?: string
  steer?: {
    turnId?: string
    /** The history Item that shows the guidance in its Turn. */
    itemId?: string
    text: string
    status: 'submitting' | 'applied' | 'rejected' | 'uncertain'
    reason?: string
  }
  steerableTurnId?: string
  canSteer: boolean
}
export type WorkControlState = {
  /** Targets with a work settings change in flight, keyed by `workTargetKey`. */
  configuring?: Record<string, true>
  draft?: WorkModes
  draftCatalog?: WorkModeCatalog
  sessions: Record<string, SessionWorkControl>
}
/** A Session id, or '' for the new Session draft (which has no Session id yet). */
export function workTargetKey(sessionId?: string | null): string {
  return sessionId ?? ''
}
export function isConfiguring(state: WorkControlState | undefined, sessionId?: string | null): boolean {
  return !!state?.configuring?.[workTargetKey(sessionId)]
}
export interface WorkControlSource {
  canConfigureSelection?: boolean
  read(): WorkControlState
  subscribe(listener: () => void): () => void
  configureDraft?(patch: Partial<WorkModes>, commandId: string): Promise<CommandReceipt>
  configure?(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt>
  enqueue(sessionId: string, text: string, commandId: string): Promise<CommandReceipt>
  remove(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
  resume(sessionId: string, commandId: string): Promise<CommandReceipt>
  steer?(sessionId: string, text: string, commandId: string, expectedTurnId: string): Promise<CommandReceipt>
  steerQueued?(sessionId: string, messageId: string, commandId: string, expectedTurnId: string): Promise<CommandReceipt>
}
