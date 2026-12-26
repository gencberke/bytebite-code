import type { ExtensionIdentity, LibraryOption } from './extension-library'
import type { ProviderView } from '../session-list/session-list-view'

export type NativeTarget = {
  id: string
  project?: LibraryOption
  harnesses: (LibraryOption & { provider: ProviderView })[]
  source: string
  add?: (name: string, url: string) => Promise<void>
}

export type Assignment = {
  target: NativeTarget
  setting?: boolean
  apply: (enabled: boolean | null) => Promise<void>
}

export type InstalledExtension = ExtensionIdentity & {
  id: string
  nativeName: string
  service?: string
  assignments?: () => Assignment[]
  excluded?: string[]
  target: NativeTarget
  enabled?: boolean
  version?: string
  setEnabled?: (enabled: boolean) => Promise<void>
}

export type LocalLibrary = {
  items: InstalledExtension[]
  targets: NativeTarget[]
  versions: { id: string; scope: string; name: string; cached: string; offered: string; newer: boolean }[]
  partial: boolean
}
