import type { ProviderView } from '@/components/session-list/session-list-view'

export type ProviderEntryInput = {
  provider: 'Codex' | 'Claude' | 'Antigravity' | 'OpenCode'
  name: string
  command: string
  configDirectory: string
  /** Pre-fills the provider's sign-in page after adding (Claude). Not saved. */
  email?: string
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
  authenticationRejected?: boolean
  identityLocked: boolean
  /** Sessions in the sidebar that run on it; removing it says what happens to them. */
  sessionCount?: number
  /** A newer version and where its update stands (GEN-80). Owner approved (GEN-137). */
  update?: ProviderEntryUpdateView
  manualUpdateCommand?: string
  /** The provider's own sign-in started from the app: running, or the reason it failed (GEN-223). */
  signIn?: { running: boolean; url: string | null; error: string | null }
  /** The maker's installer started here: running, or the reason it failed. */
  install?: { running: boolean; error: string | null }
}
/** A provider the app comes with that the user removed; adding it back brings its sessions back too. */
export type RemovedProviderView = { id: string; provider: ProviderEntryInput['provider']; mark: ProviderView }
/** What saving an instance produced: a refusal, or the saved profile. */
export type ProviderSaveResult = { error?: string; profileId?: string }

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
