import type {
  ChildRequestNotice,
  Command,
  CommandReceipt,
  MessageAttachment,
  ModelSelection,
  SkillSelection,
  WorkModeCatalog,
  WorkModeInfo
} from '../generated/contracts'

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
  readOnlyReason?: string
  senderSessionId?: string
  backgroundTaskId?: string
  delegatedTaskResult?: boolean
  /** A delegated child's open Request this message tells the parent's agent about (GEN-69). */
  childRequestId?: string
  /** What the reader is shown of that message in its place (GEN-69). */
  childRequest?: ChildRequestNotice
  id: string
  text: string
  options: WorkControlOptions & { runtimeMode: string }
  attachments?: MessageAttachment[]
  /** The Skills captured with the message (GEN-75). */
  skills?: SkillSelection[]
}
export type SessionWorkControl = {
  /** A Session may supply a host catalog independently of local provider administration. */
  models?: ReadonlyArray<{ id: string; label: string; efforts: string[]; defaultEffort?: string | null }>
  modelDisabledReason?: string
  /** A host-owned permission is informative. Editing it requires the host. */
  permission?: WorkModeInfo
  supportsAttachments?: boolean
  catalog?: WorkModeCatalog
  next: WorkControlOptions
  queue: QueuedWork[]
  /** A partial remote projection cannot establish that a queued message left. */
  partialQueue?: boolean
  appliedGuidance: string[]
  paused: boolean
  pausedReason?: string
  /**
   * How often this connection saw the queue leave a pause. Resume compares it to tell that the
   * queue ran even when the next pause arrived before the tray rendered the running queue.
   */
  unpaused?: number
  selectionReason?: string
  steer?: {
    turnId?: string
    /** The history Item that shows the guidance in its Turn. */
    itemId?: string
    /** The queued message this guidance came from. */
    queueMessageId?: string
    text: string
    status: 'submitting' | 'applied' | 'rejected' | 'uncertain'
    reason?: string
  }
  steerableTurnId?: string
  canSteer: boolean
  /** The provider can take guidance during a Turn; absent while its check is unknown. */
  providerSteers?: boolean
  imageSteeringInstance?: string
}
export type WorkControlState = {
  /** Targets with a work settings change in flight, keyed by `workTargetKey`. */
  configuring?: Record<string, true>
  draft?: WorkModes
  draftCatalog?: WorkModeCatalog
  draftModels?: Pick<SessionWorkControl, 'models' | 'modelDisabledReason' | 'permission' | 'supportsAttachments'> & {
    harness?: {
      instanceId: string
      instances: { id: string; name: string; provider: string; unavailableReason?: string }[]
      onChange: (id: string) => void
    }
  }
  sessions: Record<string, SessionWorkControl>
}
/** A Session id, or '' for the new Session draft (which has no Session id yet). */
export function workTargetKey(sessionId?: string | null): string {
  return sessionId ?? ''
}
export function isConfiguring(state: WorkControlState | undefined, sessionId?: string | null): boolean {
  return !!state?.configuring?.[workTargetKey(sessionId)]
}
/** A command ready to dispatch, or the receipt of a local refusal that dispatched nothing. */
export type BuiltCommand = { command: Command } | { refused: CommandReceipt }
export interface WorkControlSource {
  canConfigureSelection?: boolean
  read(): WorkControlState
  subscribe(listener: () => void): () => void
  configureDraft?(patch: Partial<WorkModes>, commandId: string): Promise<CommandReceipt>
  configure?(sessionId: string, patch: Partial<WorkOptions>, commandId: string): Promise<CommandReceipt>
  /** The queue command for `text` under the next model, built without dispatching it. */
  queueCommand(sessionId: string, text: string, commandId: string, stoppingTurnId?: string): BuiltCommand
  remove(sessionId: string, messageId: string, commandId: string): Promise<CommandReceipt>
  /** The edit of a waiting queued message, built without dispatching it. */
  editCommand?(
    sessionId: string,
    messageId: string,
    text: string,
    attachmentIds: string[],
    commandId: string,
    /** The message's Skills after the edit; absent keeps them. */
    skills?: SkillSelection[],
    /** The text when the editor opened, before any concurrent edits. */
    originalText?: string
  ): BuiltCommand
  resume(sessionId: string, commandId: string): Promise<CommandReceipt>
  /** The steer command for `text`, built without dispatching it. */
  steerCommand?(
    sessionId: string,
    text: string,
    commandId: string,
    expectedTurnId: string,
    skills?: SkillSelection[]
  ): BuiltCommand
  steerQueued?(sessionId: string, messageId: string, commandId: string, expectedTurnId: string): Promise<CommandReceipt>
}
