import type { ExtensionIdentity } from './extension-library'
import type { ServerInput } from './extension-view'
import type { ServerListing } from './server-directory'

/** A server to add: reviewed, already declared elsewhere, or a link the user pasted. */
export type NewServer = ExtensionIdentity & {
  input: ServerInput
  listing?: ServerListing
  /** Named by the MCP Registry, which checks the account but not the server. */
  publisher?: string
  description?: string
  projectOnly?: boolean
  /** Targets that already have this server. */
  installed?: string[]
}

export function listed(listing: ServerListing): NewServer {
  return { name: listing.name, kind: 'MCP server', listing, input: { name: listing.id, url: listing.source } }
}
