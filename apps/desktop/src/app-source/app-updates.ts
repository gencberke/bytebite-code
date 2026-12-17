export type ReleaseChannel = 'stable' | 'beta'

export interface AppUpdateSource {
  version: string
  channel: ReleaseChannel
  automatic: boolean
  save(channel: ReleaseChannel): void
  check(channel: ReleaseChannel): Promise<string | null>
  install(channel: ReleaseChannel, version: string): Promise<void>
}
