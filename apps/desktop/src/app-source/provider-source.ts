import type { CommandReceipt, ModelInfo, ModelSelection } from '../generated/contracts'

// Shared presentation seam. Instance management is present only when supported.
export type ProviderDriver = 'Codex' | 'Claude'
export type ProviderStatus =
  'unchecked' | 'checking' | 'ready' | 'missing' | 'signed-out' | 'incompatible' | 'untested' | 'failed'
export type ProviderCapabilities = { steer: boolean; questions: boolean; plan: boolean }
export type ProviderInput = {
  provider: ProviderDriver
  name: string
  command: string
  /** Empty means the provider's default configuration. */
  configDirectory: string
}
export type ProviderInstance = ProviderInput & {
  id: string
  status: ProviderStatus
  version: string | null
  models: ModelInfo[]
  catalogStale: boolean
  reason: string | null
  acknowledgedVersion: string | null
  capabilities: ProviderCapabilities
}
export type ProviderState = { selectedId: string; instances: ProviderInstance[] }

export interface ProviderSource {
  read(): ProviderState
  subscribe(listener: () => void): () => void
  unavailableReason(instanceId: string): string | undefined
  defaultSelection(instanceId: string): ModelSelection | undefined
  selectionReason(instanceId: string, selection: ModelSelection): string | undefined
  select(instanceId: string, commandId: string): Promise<CommandReceipt>
  create?(input: ProviderInput, commandId: string): Promise<CommandReceipt>
  edit?(instanceId: string, patch: Partial<ProviderInput>, commandId: string): Promise<CommandReceipt>
  remove?(instanceId: string, commandId: string): Promise<CommandReceipt>
  recheck(instanceId: string, commandId: string): Promise<CommandReceipt>
  acknowledge(instanceId: string, version: string, commandId: string): Promise<CommandReceipt>
}
