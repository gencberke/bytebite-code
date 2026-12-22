import type { ReleaseNotes } from '../lib/release-notes'

export type ReleaseChannel = 'stable' | 'beta'

export interface AppUpdateSource {
  version: string
  history: ReleaseNotes[]
  recordUpgrade(): boolean
  channel: ReleaseChannel
  automatic: boolean
  save(channel: ReleaseChannel): void
  check(channel: ReleaseChannel): Promise<ReleaseNotes | null>
  install(channel: ReleaseChannel, version: string): Promise<void>
}
