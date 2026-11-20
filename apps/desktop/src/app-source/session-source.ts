import type { Command, CommandReceipt, EngineEvent, SessionControl, Snapshot } from '../generated/contracts'
import type { HistoryReader } from './history-reader'
import type { ConversationSource } from './conversation-source'
import type { MockWorkspaceSource, WorkspaceSource } from './workspace-source'
import type { WorkControlSource } from './work-control-source'
import type { ProviderSource } from './provider-source'
import type { ChangesSource } from './changes-source'
import type { WorkspaceChangesSource } from './workspace-changes-source'
import type { SettingsSource } from './settings-source'
import type { AppearanceSource } from './appearance-source'
import type { SidePanelSource } from './side-panel-source'
import type { DiagnosticsSource } from './diagnostics-source'
import type { HistorySource } from './history-source'
import type { AttachmentSource, NativeAttachmentSource } from './attachment-source'
import type { EditorSource } from './editor-source'
import type { RevertSource } from './revert-source'

export type AttachedDraftDispatch = (
  command: Extract<Command, { kind: 'submitAttachedMessage' }>,
  isCurrent: () => boolean
) => Promise<CommandReceipt>

export type SessionMessageCommand = Extract<Command, { kind: 'startSession' | 'sendMessage' }>
export type AttachmentDraftContext = { workspace: string; projectId: string | null }

/**
 * A message command whose dispatch failed without a receipt. The engine may have
 * committed it, so it is sent again unchanged: the engine answers a repeated
 * command id with its saved receipt instead of accepting the message twice.
 */
export class UnconfirmedCommand extends Error {
  readonly command: Command

  constructor(command: Command, cause: unknown) {
    super(cause instanceof Error ? cause.message : String(cause), { cause })
    this.command = command
  }
}

export interface SessionObserver {
  snapshot(value: Snapshot): void
  event(value: EngineEvent): void
  resync(): void
  error(message: string): void
}

export interface SessionConnection {
  /** Selection bookkeeping only. History reads and unread commands have separate owners. */
  select(id?: string): Promise<void>
  /** Adopt the already reconciled control, without another transport read. The caller publishes it. */
  control?(value: SessionControl | undefined): void
  close(): void
}

/** Existing domain contracts cross this seam; native transport and setup stay behind it. */
export interface SessionSource {
  readonly historyReader: HistoryReader
  readonly conversation?: ConversationSource
  readonly workspaces?: WorkspaceSource
  readonly mockWorkspaces?: MockWorkspaceSource
  readonly workControl?: WorkControlSource
  readonly providers?: ProviderSource
  readonly changes?: ChangesSource
  readonly workspaceChanges?: WorkspaceChangesSource
  readonly settings?: SettingsSource
  readonly appearance?: AppearanceSource
  readonly sidePanels?: SidePanelSource
  readonly diagnostics?: DiagnosticsSource
  readonly history?: HistorySource
  readonly attachments?: AttachmentSource | NativeAttachmentSource
  readonly editor?: EditorSource
  readonly revert?: RevertSource
  connect(observer: SessionObserver): SessionConnection
  submit(command: Command): Promise<CommandReceipt>
  /** Fence launch submission against draft reconfiguration during attachment preparation. */
  captureAttachedDraft?(): AttachedDraftDispatch
  /** Mock-only capability: admit and save the capture with the actual user Item. */
  submitWithAttachments?(
    command: SessionMessageCommand,
    snapshotId: string,
    draft?: AttachmentDraftContext
  ): Promise<CommandReceipt>
  commandId(): string
}
