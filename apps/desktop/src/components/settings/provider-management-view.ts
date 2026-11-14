import type { ProviderView } from '@/components/session-list/session-list-view'

export type ProviderEntryInput = {
  provider: 'Codex' | 'Claude'
  name: string
  command: string
  configDirectory: string
}
export type ProviderEntryView = ProviderEntryInput & {
  id: string
  mark: ProviderView
  status: 'unchecked' | 'checking' | 'ready' | 'missing' | 'signed-out' | 'incompatible' | 'untested' | 'failed'
  version?: string
  reason?: string
  catalog: string[]
  catalogStale: boolean
  acknowledged: boolean
  identityLocked: boolean
  capabilities: string
}
