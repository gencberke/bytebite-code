import type { Command, CommandReceipt, Item, SessionDetail, Snapshot } from '../generated/contracts'
import type { ConversationSource } from './conversation-source'
import type { WorkspaceSource } from './workspace-source'
import type { WorkControlSource } from './work-control-source'
import type { ProviderSource } from './provider-source'
import type { ChangesSource } from './changes-source'
import type { SettingsSource } from './settings-source'
import type { DiagnosticsSource } from './diagnostics-source'
import type { HistorySource } from './history-source'

/** The indexed content cache is shared by both sources; fragments notify only their Item. */
export interface ItemReader {
  item(id: string): Item | undefined
  subscribe(id: string, listener: () => void): () => void
}

export interface SessionObserver {
  snapshot(value: Snapshot): void
  detail(value: SessionDetail | undefined): void
  error(message: string): void
  removed(id: string): void
}

export interface SessionConnection {
  /** Read the selection. The separate selectSession command owns the unread mutation. */
  select(id?: string): Promise<void>
  readonly items: ItemReader
  close(): void
}

/** Existing domain contracts cross this seam; native transport and setup stay behind it. */
export interface SessionSource {
  readonly conversation?: ConversationSource
  readonly workspaces?: WorkspaceSource
  readonly workControl?: WorkControlSource
  readonly providers?: ProviderSource
  readonly changes?: ChangesSource
  readonly settings?: SettingsSource
  readonly diagnostics?: DiagnosticsSource
  readonly history?: HistorySource
  connect(observer: SessionObserver): SessionConnection
  submit(command: Command): Promise<CommandReceipt>
  commandId(): string
}
