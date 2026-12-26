import type {
  CommandCatalog,
  CommandReceipt,
  ModelInfo,
  ModelSelection,
  PermissionLevel,
  ProviderProfile,
  ProviderUpdates,
  ProviderUsageLimits
} from '../generated/contracts'

// Shared presentation seam. Instance management is present only when supported.
export type ProviderDriver = 'Codex' | 'Claude' | 'Antigravity' | 'OpenCode'
export type ProviderStatus =
  'unchecked' | 'checking' | 'ready' | 'missing' | 'signed-out' | 'incompatible' | 'unsupported' | 'failed'
export type ProviderCapabilities = { steer: boolean; questions: boolean; plan: boolean }
export type ProviderInput = {
  provider: ProviderDriver
  name: string
  command: string
  /** The named profile directory the adapter reads; empty lets the app create one (GEN-223). */
  configDirectory: string
}
/** The provider's own sign-in started from the app: running, or the reason it failed (GEN-223). */
export type ProviderSignInState = { running: boolean; url: string | null; error: string | null }
/** The maker's own installer started from the app: running, or the reason it failed. */
export type ProviderInstallState = { running: boolean; error: string | null }
export type ProfileRevision = Pick<ProviderProfile, 'id' | 'revision'>
export type ProviderInstance = ProviderInput & {
  profile?: ProfileRevision & Pick<ProviderProfile, 'executablePath'>
  id: string
  canCheck?: boolean
  authenticationRejected?: boolean
  status: ProviderStatus
  version: string | null
  models: ModelInfo[]
  catalogStale: boolean
  reason: string | null
  titleGeneration?: boolean
  dashboardGeneration?: boolean
  titleUnavailableReason?: string
  capabilities: ProviderCapabilities
  signIn?: ProviderSignInState
  install?: ProviderInstallState
  /**
   * The provider's own runtime modes (permissions), each at its level of the shared permission
   * ladder, and the one it starts in, when it has them.
   */
  runtimeModes?: { modes: { id: string; label: string; level: PermissionLevel }[]; defaultId: string }
}
/** A provider ByteBite Code comes with that the user took out of the app (GEN-352). */
export type RemovedProviderEntry = { id: string; provider: ProviderDriver }
export type ProviderState = {
  selectedId: string
  instances: ProviderInstance[]
  /** Providers the user removed and can add back as the same instance. */
  removed?: RemovedProviderEntry[]
  updates?: ProviderUpdates
  /** Each signed-in account's plan limits, as the engine last read them (GEN-202). */
  usageLimits?: ProviderUsageLimits[]
}

export interface ProviderSource {
  read(): ProviderState
  subscribe(listener: () => void): () => void
  unavailableReason(instanceId: string): string | undefined
  defaultSelection(instanceId: string): ModelSelection | undefined
  selectionReason(instanceId: string, selection: ModelSelection): string | undefined
  select(instanceId: string, commandId: string): Promise<CommandReceipt>
  create?(input: ProviderInput, commandId: string): Promise<CommandReceipt>
  edit?(
    instanceId: string,
    patch: Partial<ProviderInput>,
    commandId: string,
    target?: ProfileRevision
  ): Promise<CommandReceipt>
  /** Removes an added account (`target` names its profile) or a provider the app comes with. */
  remove?(instanceId: string, commandId: string, target?: ProfileRevision): Promise<CommandReceipt>
  /** Adds a removed provider back as the same instance, so its Sessions can continue. */
  restore?(instanceId: string, commandId: string): Promise<CommandReceipt>
  recheck(instanceId: string, commandId: string): Promise<CommandReceipt>
  /** Installs a missing provider with its maker's own installer, then checks it. */
  install?(instanceId: string, commandId: string): Promise<CommandReceipt>
  cancelInstall?(instanceId: string, commandId: string): Promise<CommandReceipt>
  /** Runs the provider's own sign-in for this instance; the email pre-fills it where supported. */
  signIn?(instanceId: string, email: string | null, commandId: string): Promise<CommandReceipt>
  cancelSignIn?(instanceId: string, commandId: string): Promise<CommandReceipt>
  /** Reads every account's plan limits again. */
  refreshUsageLimits?(commandId: string, reason: 'open' | 'manual'): Promise<CommandReceipt>
  /** Something shows the plan limits, or nothing does any more: the engine refreshes them only meanwhile. */
  watchUsageLimits?(watching: boolean, commandId: string): Promise<CommandReceipt>
  /**
   * A composer shows this instance and folder: the engine reads its commands and Skills when it has
   * none or they are old; `force` reads them now (Retry). The catalog arrives through
   * `readCommandCatalogs`; nothing is saved.
   */
  readCommandCatalog?(instanceId: string, workspace: string, force: boolean): Promise<void>
  /**
   * Each provider instance and folder's own commands and Skills, as the engine last read them
   * (GEN-75). Apart from `read`, so that a list changing re-renders only the composer.
   */
  readCommandCatalogs?(): CommandCatalog[]
  subscribeCommandCatalogs?(listener: () => void): () => void
}
