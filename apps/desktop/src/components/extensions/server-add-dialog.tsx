import { useRef, useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { Field } from '@/components/ui/field'
import { CheckLgIcon, ShieldCheckIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { PendingIcon } from '@/components/ui/pending-icon'
import { RowButton } from '@/components/ui/row-button'
import { SelectButton } from '@/components/ui/select-button'
import { ResourceIcon } from './extension-artwork'
import { matches } from './extension-directory'
import type { ExtensionIdentity, LibraryOption } from './extension-library'
import type { InstalledExtension, NativeTarget, ServerInput } from './extension-view'
import { serverDirectory, type ServerListing } from './server-directory'
import { addedServer, harnessNames, joined, validName, validUrl } from './server-products'
import { ServerSignIn, SignInError, type ServerSignIns } from './server-sign-in'

/** A server to add: reviewed, already declared elsewhere, or a link the user pasted. */
export type NewServer = ExtensionIdentity & {
  input: ServerInput
  listing?: ServerListing
  projectOnly?: boolean
  /** Targets that already have this server. */
  installed?: string[]
}
type Result = 'saving' | { added: string } | { failed: string }

export function listed(listing: ServerListing): NewServer {
  return { name: listing.name, kind: 'MCP server', listing, input: { name: listing.id, url: listing.source } }
}

function pasted(text: string): NewServer | undefined {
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
  view: (item: InstalledExtension) => void
}) {
  const [text, type] = useState('')
  const [server, choose] = useState(start)
  const [name, rename] = useState(start?.input.name ?? '')
  const available = projects.filter((p) => targets.some((target) => target.project?.id === p.id))
  const [project, setProject] = useState(start?.projectOnly ? (available[0]?.id ?? '') : '')
  const [skipped, skip] = useState<string[]>([])
  const [results, record] = useState<Record<string, Result>>()
  const [reviewing, review] = useState(true)
  const running = useRef(false)
  const link = pasted(text)
  const suggestions = link
    ? [link]
    : text.trim()
      ? serverDirectory.filter((item) => matches(item, text, '')).map(listed)
      : []
  const scoped = targets.filter((target) => (target.project?.id ?? '') === project)
  const added = (target: NativeTarget) => {
    const result = results?.[target.id]
    return typeof result === 'object' && 'added' in result ? result.added : undefined
  }
  const has = (target: NativeTarget) =>
    !!added(target) ||
    !!server?.installed?.includes(target.id) ||
    (!!server?.listing && items.some((item) => item.target.id === target.id && item.service === server.listing!.name))
  const chosen = scoped.filter((target) => !skipped.includes(target.id) && !has(target))
  const custom = !!server && 'url' in server.input && !server.listing
  const working = !!results && Object.values(results).includes('saving')
  const failures = targets.filter((target) => {
    const result = results?.[target.id]
    return typeof result === 'object' && 'failed' in result
  })
  const naming = custom || failures.length > 0
  const select = (next: NewServer) => {
    choose(next)
    rename(next.input.name)
  }
  // Each harness keeps its own file, so one failure leaves the others in place.
  const add = async (destinations: NativeTarget[]) => {
    if (!server || running.current) return
    running.current = true
    review(false)
    record((all) => ({ ...all, ...Object.fromEntries(destinations.map(({ id }) => [id, 'saving' as const])) }))
    for (const target of destinations) {
      let result: Result = { added: name }
      try {
        await target.add!({ ...server.input, name })
      } catch (e) {
        result = { failed: e instanceof Error ? e.message : String(e) }
      }
      record((all) => ({ ...all, [target.id]: result }))
    }
    running.current = false
    refresh()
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
                    : 'No match. Paste the server’s link from its documentation.'}
                </p>
              )}
            </div>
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
                <div className="flex flex-wrap items-center justify-between gap-2 text-row">
                  <span>Use in</span>
                  <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                      <SelectButton
                        aria-label={'Use in: ' + (available.find((p) => p.id === project)?.name ?? 'All projects')}
                      >
                        {available.find((p) => p.id === project)?.name ?? 'All projects'}
                      </SelectButton>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" className="min-w-48">
                      <DropdownMenuRadioGroup value={project} onValueChange={setProject}>
                        {!server.projectOnly && <DropdownMenuRadioItem value="">All projects</DropdownMenuRadioItem>}
                        {available.map((p) => (
                          <DropdownMenuRadioItem key={p.id} value={p.id}>
                            {p.name}
                          </DropdownMenuRadioItem>
                        ))}
                      </DropdownMenuRadioGroup>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>
                <div role="group" aria-label="Harnesses" className="text-row">
                  {scoped.map((target) => {
                    const installed = has(target)
                    const label = harnessNames(target)
                    return (
                      <label
                        key={target.id}
                        className="flex min-h-11 flex-wrap items-center gap-x-3 border-b last:border-b-0"
                      >
                        <Checkbox
                          checked={installed || !skipped.includes(target.id)}
                          disabled={installed}
                          aria-label={label}
                          onCheckedChange={(value) =>
                            skip(value ? skipped.filter((id) => id !== target.id) : [...skipped, target.id])
                          }
                        />
                        {target.harnesses.map((p) => (
                          <ProviderMark key={p.id} provider={p.provider} iconClassName="size-4" />
                        ))}
                        <span aria-hidden="true">{label}</span>
                        <span className="ml-auto break-all text-muted-foreground">
                          {installed ? 'Already added' : target.source}
                        </span>
                      </label>
                    )
                  })}
                </div>
                {!scoped.length && (
                  <p role="status" className="text-row text-muted-foreground">
                    No harness configuration can be changed here.
                  </p>
                )}
                {project && (
                  <p className="text-row text-muted-foreground">
                    Saved in the project folder. Git can share these files with other people.
                  </p>
                )}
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
                <div className="text-row" aria-live="polite">
                  {targets
                    .filter((target) => results?.[target.id])
                    .map((target) => {
                      const result = results![target.id]!
                      const savedAs = added(target)
                      const item = savedAs ? addedServer(items, target, savedAs) : undefined
                      return (
                        <div
                          key={target.id}
                          className="flex min-h-11 flex-wrap items-center gap-3 border-b py-1 last:border-b-0"
                        >
                          {target.harnesses.map((p) => (
                            <ProviderMark key={p.id} provider={p.provider} iconClassName="size-4" />
                          ))}
                          <span aria-hidden="true" className="mr-auto">
                            {harnessNames(target)}
                          </span>
                          {result === 'saving' ? (
                            <span className="inline-flex items-center gap-1.5 text-muted-foreground">
                              <PendingIcon className="size-3.5" />
                              Adding…
                            </span>
                          ) : 'failed' in result ? (
                            <>
                              <Button
                                size="sm"
                                variant="outline"
                                disabled={working || reloading}
                                aria-label={'Try again for ' + harnessNames(target)}
                                onClick={() => void add([target])}
                              >
                                Try again
                              </Button>
                              <p role="alert" className="basis-full text-destructive">
                                {result.failed}
                              </p>
                            </>
                          ) : target.approval ? (
                            <span className="text-muted-foreground">Claude Code asks before using it</span>
                          ) : item && !target.project && server.listing?.signIn !== false ? (
                            <>
                              <ServerSignIn item={item} name={server.name} signIns={signIns} />
                              <SignInError item={item} signIns={signIns} />
                            </>
                          ) : (
                            <span className="inline-flex items-center gap-1.5 text-muted-foreground">
                              <CheckLgIcon className="size-3.5" />
                              Added
                            </span>
                          )}
                        </div>
                      )
                    })}
                </div>
                {failures.length > 0 && !working && (
                  <p className="text-row text-muted-foreground">
                    {joined(failures.map(harnessNames))} kept its previous settings. The other harnesses are not
                    affected.
                  </p>
                )}
                {!server.listing && !project && !working && (
                  <p className="text-row text-muted-foreground">Sign in only if this server uses an account.</p>
                )}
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
                      const item = targets
                        .map((target) => {
                          const savedAs = added(target)
                          return savedAs ? addedServer(items, target, savedAs) : undefined
                        })
                        .find(Boolean)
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
