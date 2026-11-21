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
  canCheck?: boolean
  profile?: { id: string; revision: string; executablePath: string | null }
  /**
   * `unsupported`: older than the supported range, so it warns and work continues; `incompatible`:
   * a version known to be broken, so work is refused (D-54, GEN-136).
   */
  status: 'unchecked' | 'checking' | 'ready' | 'missing' | 'signed-out' | 'unsupported' | 'incompatible' | 'failed'
  version?: string
  reason?: string
  catalog: string[]
  catalogStale: boolean
  identityLocked: boolean
  capabilities: string
  /** A newer version and where its update stands (GEN-80). Owner approved (GEN-137). */
  update?: ProviderEntryUpdateView
  manualUpdateCommand?: string
}

export type ProviderEntryUpdateView = {
  latestVersion: string
  /** `outdated`: the installer finished and the target version is still unconfirmed. */
  state: 'available' | 'updating' | 'failed' | 'outdated'
  versionUnverified?: boolean
  /** An update or retry of this provider waits for its receipt; its button is disabled meanwhile. */
  pending?: boolean
  /** The installer's latest line while it runs, or its last output after a failure. */
  output?: string
  /** Set when ByteBite Code cannot run the update itself: the command the user runs instead. */
  manualCommand?: string
  /** An alternative after an updatable install failed or stayed outdated. Retry remains available. */
  fallbackCommand?: string
}
