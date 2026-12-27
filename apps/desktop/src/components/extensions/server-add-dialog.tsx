import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import { ShieldCheckIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { ResourceIcon } from './extension-artwork'
import { matches } from './extension-directory'
import type { ExtensionIdentity, LibraryOption } from './extension-library'
import type { InstalledExtension, NativeTarget, ServerInput } from './extension-view'
import { findExtension } from './extension-requests'
import { serverDirectory, type ServerListing } from './server-directory'
import { harnessNames, validName, validUrl } from './server-products'
import { ServerDestinations, ServerResults, useServerSetup } from './server-setup'
import type { ServerSignIns } from './server-sign-in'

/** A server to add: reviewed, already declared elsewhere, or a link the user pasted. */
export type NewServer = ExtensionIdentity & {
  input: ServerInput
  listing?: ServerListing
  projectOnly?: boolean
  /** Targets that already have this server. */
  installed?: string[]
}

export function listed(listing: ServerListing): NewServer {
  return { name: listing.name, kind: 'MCP server', listing, input: { name: listing.id, url: listing.source } }
}

export function pasted(text: string): NewServer | undefined {
  const url = text.trim()
  if (!validUrl(url)) return undefined
  const known = serverDirectory.find((entry) => entry.source === url)
  if (known) return listed(known)
  const { hostname } = new URL(url)
  const name = hostname.replace(/^(mcp|api|www)\./, '')
  return {
    name: hostname,
    kind: 'MCP server',
    artwork: null,
    input: { name: name.replace(/[^a-zA-Z0-9_-]/g, '-').slice(0, 40), url }
  }
}

export function ServerAddDialog({
  start,
  targets,
  items,
  projects,
  signIns,
  refresh,
  reloading,
  close,
  ask,
  view
}: {
  start?: NewServer
  targets: NativeTarget[]
  items: InstalledExtension[]
  projects: LibraryOption[]
  signIns: ServerSignIns
  refresh: () => void
  reloading: boolean
  close: () => void
  ask: (text: string) => void
  view: (item: InstalledExtension) => void
}) {
  const [text, type] = useState('')
  const [server, choose] = useState(start)
  const setup = useServerSetup({ server, targets, items, projects, refresh, name: start?.input.name })
  const { name, rename, chosen, results, reviewing, review, working, failures, add } = setup
  const link = pasted(text)
  const suggestions = link
    ? [link]
    : text.trim()
      ? serverDirectory.filter((item) => matches(item, text, '')).map(listed)
      : []
  const custom = !!server && 'url' in server.input && !server.listing
  const naming = custom || failures.length > 0
  const select = (next: NewServer) => {
    choose(next)
    rename(next.input.name)
  }
  return (
    <Dialog open onOpenChange={(value) => !value && !working && close()}>
      <DialogContent className="max-h-11/12 overflow-y-auto" showCloseButton={!working}>
        {!server ? (
          <>
            <DialogHeader>
              <DialogTitle>Add MCP server</DialogTitle>
              <DialogDescription>Enter a name, or paste the server’s link.</DialogDescription>
            </DialogHeader>
            <Field label="Name or link">
              <Input
                value={text}
                maxLength={2048}
                placeholder="ElevenLabs or https://…"
                onChange={(event) => type(event.currentTarget.value)}
              />
            </Field>
            <div className="space-y-1">
              {suggestions.map((item) => (
                <RowButton
                  key={item.name}
                  aria-label={'Set up ' + item.name}
                  className="min-h-14 gap-3 px-2"
                  onClick={() => select(item)}
                >
                  <ResourceIcon item={item} />
                  <span className="flex min-w-0 flex-col text-row">
                    <span className="truncate font-medium">{item.name}</span>
                    <span className="truncate text-muted-foreground">
                      {item.listing?.description ?? 'MCP server · Not verified'}
                    </span>
                  </span>
                </RowButton>
              ))}
              {text.trim() && !suggestions.length && (
                <p role="status" className="px-2 py-3 text-row text-muted-foreground">
                  {/^https?:/.test(text.trim())
                    ? 'Use an HTTPS link without credentials, query parameters or fragments.'
                    : 'No match. Paste its link, or ask an agent to find it.'}
                </p>
              )}
            </div>
            <DialogFooter className="sm:justify-start">
              <Button variant="ghost" onClick={() => ask(findExtension(text))}>
                Ask an agent
              </Button>
            </DialogFooter>
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle className="flex items-center gap-3">
                <ResourceIcon item={server} />
                {reviewing
                  ? 'Add ' + server.name
                  : working
                    ? 'Setting up ' + server.name
                    : failures.length
                      ? 'Some harnesses need attention'
                      : server.name + ' is added'}
              </DialogTitle>
              <DialogDescription>
                {reviewing
                  ? (server.listing?.description ?? 'Choose where this server is available.')
                  : 'New sessions can use it. Restart open sessions to use it there.'}
              </DialogDescription>
            </DialogHeader>
            {reviewing ? (
              <>
                {'url' in server.input && (
                  <div className="flex flex-wrap items-center justify-between gap-2 text-row text-muted-foreground">
                    <span className="inline-flex items-center gap-1">
                      {server.listing && <ShieldCheckIcon className="size-3.5" />}
                      {server.listing ? 'Verified address' : 'Not verified'}
                    </span>
                    <span className="break-all">{server.input.url}</span>
                  </div>
                )}
                {naming && (
                  <Field label="Server name">
                    <Input value={name} maxLength={40} onChange={(event) => rename(event.currentTarget.value)} />
                  </Field>
                )}
                {naming && !validName(name) && (
                  <p className="text-row text-destructive">
                    Use an unreserved name with letters, numbers, hyphens or underscores.
                  </p>
                )}
                <ServerDestinations setup={setup} />
                {!server.listing && (
                  <p className="text-row text-status-warning-text">
                    Only add this if you trust its publisher. It can receive what an agent sends to its tools.
                  </p>
                )}
                <DialogFooter>
                  <Button variant="outline" onClick={() => (start || results ? close() : choose(undefined))}>
                    {start || results ? 'Cancel' : 'Back'}
                  </Button>
                  <Button disabled={!chosen.length || !validName(name) || reloading} onClick={() => void add(chosen)}>
                    {chosen.length === 1
                      ? 'Add to ' + harnessNames(chosen[0]!)
                      : chosen.length
                        ? 'Add to ' + chosen.length + ' harnesses'
                        : 'Add'}
                  </Button>
                </DialogFooter>
              </>
            ) : (
              <>
                <ServerResults setup={setup} signIns={signIns} reloading={reloading} />
                <DialogFooter>
                  {failures.length > 0 && (
                    <Button variant="ghost" disabled={working} onClick={() => review(true)}>
                      Change name
                    </Button>
                  )}
                  <Button
                    variant="outline"
                    disabled={working || reloading}
                    onClick={() => {
                      const item = setup.saved()
                      if (item) view(item)
                      else close()
                    }}
                  >
                    View details
                  </Button>
                  <Button disabled={working} onClick={close}>
                    Done
                  </Button>
                </DialogFooter>
              </>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
