import type { WorkspaceFilesSource } from './workspace-files-source'
import type { BackgroundTasksSource } from './background-tasks-source'
import type { Command, CommandReceipt, EngineEvent, SessionControl, Snapshot } from '../generated/contracts'
import type { HistoryReader } from './history-reader'
import type { ConversationSource } from './conversation-source'
import type { WorkspaceSource } from './workspace-source'
import type { WorkControlSource } from './work-control-source'
import type { ProviderSource } from './provider-source'
import type { WorkspaceChangesSource } from './workspace-changes-source'
import type { SettingsSource } from './settings-source'
import type { AppearanceSource } from './appearance-source'
import type { CustomScenesSource } from './custom-scenes-source'
import type { SidePanelSource } from './side-panel-source'
import type { SidebarPreferencesSource } from './sidebar-preferences-source'
import type { DiagnosticsSource } from './diagnostics-source'
import type { UsageHistorySource } from './usage-history-source'
import type { NativeAttachmentSource } from './attachment-source'
import type { EditorSource } from './editor-source'
import type { FirstRunSource } from './first-run-source'
import type { BranchSource } from './branch-source'
import type { WorktreeSource } from './worktree-source'
import type { SessionCheckoutsSource } from './session-checkouts-source'
import type { ArchivedSessionsSource, InactivityArchiveSource, SessionArchiveSource } from './session-archive-source'
import type { NotificationSettingsSource } from './notifications-source'
import type { KeepAwakeSource } from './keep-awake-source'
import type { ResourceUsageSource } from './resource-usage-source'

export type AttachedDraftDispatch = (
  command: Extract<Command, { kind: 'submitAttachedMessage' }>,
  isCurrent: () => boolean
) => Promise<CommandReceipt>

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
  /** A remote cursor advanced. Mounted histories can replay changes without
   * replacing their visible windows. */
  refresh?(changed?: ReadonlySet<string>): Promise<void> | void
  watches?(changed: ReadonlySet<string>): boolean
  resync(): void
  error(message: string): void
}

export interface SessionConnection {
  /** Selection bookkeeping only. History reads and unread commands have separate owners. */
  select(id?: string): Promise<void>
  /** Adopt the already reconciled control, without another transport read. The caller publishes it. */
  control?(value: SessionControl | undefined): void
  /**
   * Adopt the current controls of the open Session's delegated children that wait on a Request
   * (GEN-69): their questions show in the parent, which `parentSessionId` names.
   */
  childControls?(values: SessionControl[], parentSessionId: string | undefined): void
  close(): void
}

/** Existing domain contracts cross this seam; native transport and setup stay behind it. */
export interface SessionSource {
  /** Separate local drafts and retry identities from each paired device grant. */
  readonly draftScope?: string
  /** Only a visible pane acknowledges the Session it displays. */
  show?(visible: boolean): void
  /** A remote launch inherits a host-confirmed workspace and provider from an existing session. */
  prepareStart?(sessionId: string): Promise<import('../generated/contracts').RemoteTemplate>
  clearStart?(): void
  canOperate?(): boolean
  /** Host permission is live and independent of the provider's fork support. */
  canManageSessions?(): boolean
  /** Another selection on the window's existing connection. Closing it releases only that view. */
  createPane?(purpose?: 'side-chat'): SessionSource
  readonly dashboard?: import('./dashboard-source').DashboardSource
  readonly extensions?: {
    read(): Promise<import('../generated/contracts').ExtensionInventory>
    marketplace(
      request: import('../generated/contracts').MarketplaceRequest,
      signal?: AbortSignal
    ): Promise<import('../generated/contracts').MarketPlugin[]>
    /** The user finished with an agent's proposal. */
    resolveProposal?(sessionId: string, proposalId: string, accepted: boolean): Promise<void>
    /** Public sources. Each asks the network only when called. */
    searchRegistry?(query: string): Promise<import('../generated/contracts').RegistrySearch>
    findSkills?(repository: string): Promise<import('../generated/contracts').SkillRepository>
    /** Both return the added Skill's folder identity. */
    addSkill?(repository: string, commit: string, path: string): Promise<string>
    /** Undefined when the user closes the folder dialog. */
    addSkillFolder?(): Promise<string | undefined>
    change(change: import('../generated/contracts').ExtensionChange): Promise<void>
    /** The harness opens the browser. Aborting stops it. */
    signIn(request: import('../generated/contracts').ServerSignIn, signal: AbortSignal): Promise<void>
  }
  readonly externalSessions?: {
    preview(projectId: string, instance: string): Promise<import('../generated/contracts').ExternalSessions>
    refresh?(sessionId: string): Promise<number>
    importSession(projectId: string, instance: string, revision: string): Promise<string>
  }
  readonly backgroundTasks?: BackgroundTasksSource
  readonly historyReader: HistoryReader
  readonly sessionSearch?: import('./session-search-source').SessionSearchSource
  readonly conversation?: ConversationSource
  readonly workspaces?: WorkspaceSource
  readonly workControl?: WorkControlSource
  readonly appUpdates?: import('./app-updates').AppUpdateSource
  readonly providers?: ProviderSource
  readWorkspaceMentions?(
    sessionId: string | null,
    workspace: string
  ): Promise<import('../generated/contracts').WorkspaceMentionIndex | null>
  readonly workspaceFiles?: WorkspaceFilesSource
  /** Reads a linked HTML page for an isolated frame. Absent where the webview cannot isolate one. */
  openPagePreview?(sessionId: string, path: string): Promise<import('../generated/contracts').PagePreview>
  /** The address a linked workspace recording plays from. */
  audioUrl?(sessionId: string, path: string, revision?: string): string
  readDocumentRange?(
    sessionId: string,
    path: string,
    revision: string,
    start: number,
    limit: number
  ): Promise<ArrayBuffer>
  readonly workspaceChanges?: WorkspaceChangesSource
  readonly settings?: SettingsSource
  readonly appearance?: AppearanceSource
  readonly customScenes?: CustomScenesSource
  readonly sidePanels?: SidePanelSource
  readonly sidebarPreferences?: SidebarPreferencesSource
  readonly sessionArchive?: SessionArchiveSource
  readonly archivedSessions?: ArchivedSessionsSource
  readonly inactivityArchive?: InactivityArchiveSource
  readonly archiveRetention?: InactivityArchiveSource
  readonly outputRetention?: InactivityArchiveSource
  readonly previewOutputDeletion?: (days: number) => Promise<import('../generated/contracts').OutputDeletionPreview>
  readonly notifications?: NotificationSettingsSource
  readonly firstRun?: FirstRunSource
  readonly diagnostics?: DiagnosticsSource
  readonly usageHistory?: UsageHistorySource
  readonly attachments?: NativeAttachmentSource
  readonly editor?: EditorSource
  readonly branches?: BranchSource
  readonly worktrees?: WorktreeSource
  readonly sessionCheckouts?: SessionCheckoutsSource
  readonly keepAwake?: KeepAwakeSource
  readonly resourceUsage?: ResourceUsageSource
  connect(observer: SessionObserver): SessionConnection
  submit(command: Command): Promise<CommandReceipt>
  /** Fence launch submission against draft reconfiguration during attachment preparation. */
  captureAttachedDraft?(): AttachedDraftDispatch
  commandId(): string
}
