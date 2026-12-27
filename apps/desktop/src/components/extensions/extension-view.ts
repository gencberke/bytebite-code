import type { ExtensionIdentity, LibraryOption } from './extension-library'
import type { ProviderView } from '../session-list/session-list-view'

/** A reviewed address, or an entry whose address only the engine knows. */
export type ServerInput =
  | { name: string; url: string }
  | { name: string; from: { declaration: string; sourceRevision: string; server: string } }

export type NativeTarget = {
  id: string
  project?: LibraryOption
  harnesses: (LibraryOption & { provider: ProviderView })[]
  source: string
  approval?: boolean
  add?: (server: ServerInput) => Promise<void>
}

export type Assignment = {
  target: NativeTarget
  setting?: boolean
  rejection?: boolean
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
  /** Equal values name the same server address. */
  endpoint?: string
  /** Set when another harness can receive this server without losing settings. */
  origin?: Extract<ServerInput, { from: unknown }>['from']
  remove?: () => Promise<void>
  signIn?: (signal: AbortSignal) => Promise<void>
}

export type PluginListing = {
  selector: string
  origin: string
  version?: string | null
  installed: boolean
  actions: { label: string; run: () => Promise<void> }[]
}
export type Marketplace = {
  id: string
  name: string
  provider: ProviderView
  packages: boolean
  list: (signal: AbortSignal) => Promise<PluginListing[]>
  direct?: { example: string; install: (selector: string) => Promise<void> }
}
export type LocalLibrary = {
  markets: Marketplace[]
  items: InstalledExtension[]
  targets: NativeTarget[]
  versions: { id: string; scope: string; name: string; cached: string; offered: string; newer: boolean }[]
  partial: boolean
}
