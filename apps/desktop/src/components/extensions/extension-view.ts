import type { ExtensionIdentity, LibraryOption } from './extension-library'
import type { ProviderView } from '../session-list/session-list-view'

/** A reviewed address, or an entry whose address only the engine knows. */
export type ServerInput =
  | { name: string; url: string }
  | { name: string; from: { declaration: string; sourceRevision: string; server: string } }

/** A reviewed Skill folder another harness can link to. */
export type SkillOrigin = { directory: string; name: string; revision: string }

export type NativeTarget = {
  id: string
  project?: LibraryOption
  harnesses: (LibraryOption & { provider: ProviderView })[]
  source: string
  approval?: boolean
  /** Harnesses that keep their own Skills in this folder. */
  owners?: string[]
  link?: (from: SkillOrigin) => Promise<void>
  /** This harness's own on and off setting for a Skill. */
  skillRule?: {
    /** The setting covers every Skill with this name, not one file. */
    byName: boolean
    setting: (skill: { file: string; name: string }) => boolean | undefined
    apply: (from: SkillOrigin, enabled: boolean | null) => Promise<void>
  }
  /** Name the agent's proposal when the server comes from one. */
  add?: (server: ServerInput, proposal?: string) => Promise<void>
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
  /** Entries with one `folder` are the same Skill. Removing a link keeps it. */
  skill?: { folder: string; file: string; from: SkillOrigin; unlink?: () => Promise<void> }
  setEnabled?: (enabled: boolean) => Promise<void>
  /** Equal values name the same server address. */
  endpoint?: string
  /** The agent whose approved proposal added it. */
  addedBy?: { agent: string; session: string }
  /** Set when another harness can receive this server without losing settings. */
  origin?: Extract<ServerInput, { from: unknown }>['from']
  remove?: () => Promise<void>
  signIn?: (signal: AbortSignal) => Promise<void>
}

export type RegistryListing = { name: string; publisher: string; description: string; url: string }
export type SkillListing = { name: string; path: string }
/** Public sources. Nothing is asked until the user searches one. */
export type ExtensionSources = {
  searchRegistry: (query: string) => Promise<{ servers: RegistryListing[]; unsupported: number }>
  findSkills: (repository: string) => Promise<{ repository: string; commit: string; skills: SkillListing[] }>
  addSkill: (repository: string, commit: string, path: string) => Promise<string>
  addSkillFolder: () => Promise<string | undefined>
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

/** What an agent asks to change. The user decides on its card. */
export type ProposedExtension =
  | { kind: 'addServer'; name: string; url: string; instances: string[] }
  | {
      kind: 'changeServer'
      name: string
      action: 'turnOn' | 'turnOff' | 'remove'
      /** One declaration each: its file and the server's ID there. */
      entries: { file: string; name: string }[]
    }
