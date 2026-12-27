import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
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
import { FolderIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { ResourceIcon } from './extension-artwork'
import { matches } from './extension-directory'
import { profiles, type Profile } from './extension-samples'
import { HarnessPicker, HarnessStatus, Publisher, ScopeChoice, WrittenPlaces } from './shared-harnesses'
import type { SharedInstalls } from './shared-install-state'
import { catalog, list, localSkill, marks, profileName, type Product } from './shared-samples'

/** What the pasted text is. Only its shape is read, nothing is fetched. */
function recognize(text: string): Product | undefined {
  const value = text.trim()
  if (!/^https:\/\/[^\s@?#]+\.[^\s@?#]+$/.test(value)) return undefined
  const url = new URL(value)
  const repository = url.hostname === 'github.com'
  const parts = url.pathname.split('/').filter(Boolean)
  if (repository && parts.length < 2) return undefined
  const name = repository ? parts[1]!.replace(/\.git$/, '') : url.hostname.replace(/^(mcp|api|www)\./, '')
  const route = repository ? ('Skill files' as const) : ('MCP server' as const)
  return {
    id: name.replaceAll('.', '-'),
    name,
    kind: repository ? 'Skill' : 'MCP server',
    publisher: repository ? parts[0]! : url.hostname,
    verified: false,
    source: url.hostname + url.pathname,
    description: repository ? 'Skills from this repository.' : 'Remote MCP server.',
    signIn: !repository,
    routes: Object.fromEntries(marks.map((mark) => [mark, route]))
  }
}

export function SharedAddDialog({
  start,
  initial = '',
  results = false,
  state,
  close,
  open,
  ask,
  added: record
}: {
  start?: Product
  initial?: string
  results?: boolean
  state: SharedInstalls
  close: () => void
  open: (product: Product) => void
  ask: (request: string) => void
  /** Lets the page list a product that no catalog knows. */
  added: (product: Product) => void
}) {
  const [text, type] = useState(initial)
  const [product, choose] = useState(start)
  const [chosen, pick] = useState<Profile[]>(start ? marks.filter((mark) => start.routes[mark]) : marks)
  const [project, setProject] = useState('')
  const [added, finish] = useState(results)
  const install = product && state.installs[product.id]
  const found = recognize(text)
  const named = text.trim() && !found ? catalog.filter((item) => matches(item, text, '')) : []
  const select = (item: Product) => {
    if (state.installs[item.id]) return open(item)
    choose(item)
    pick(marks.filter((mark) => item.routes[mark]))
  }
  const suggestions = found ? [found] : named
  const pending = install && Object.values(install.access).some((s) => s === 'adding' || s === 'waiting')
  const waiting = install ? marks.filter((mark) => install.access[mark] === 'signIn') : []
  return (
    <Dialog open onOpenChange={(value) => !value && close()}>
      <DialogContent className="max-h-11/12 overflow-y-auto">
        {!product ? (
          <>
            <DialogHeader>
              <DialogTitle>Add extension</DialogTitle>
              <DialogDescription>Enter a name, or paste a server or GitHub link.</DialogDescription>
            </DialogHeader>
            <Field label="Name or link">
              <Input
                value={text}
                placeholder="ElevenLabs or https://…"
                onChange={(event) => type(event.currentTarget.value)}
              />
            </Field>
            <div className="space-y-1">
              {suggestions.map((item) => (
                <RowButton key={item.id} className="min-h-14 gap-3 px-2" onClick={() => select(item)}>
                  <ResourceIcon item={item} />
                  <span className="flex min-w-0 flex-col text-row">
                    <span className="truncate font-medium">{item.name}</span>
                    {found ? (
                      <span className="truncate text-muted-foreground">
                        {item.kind === 'Skill' ? 'Skills from GitHub' : 'MCP server'} · {item.publisher}
                      </span>
                    ) : (
                      <Publisher product={item} />
                    )}
                  </span>
                  {state.installs[item.id] && <span className="ml-auto text-row text-muted-foreground">Installed</span>}
                </RowButton>
              ))}
              {text.trim() && !suggestions.length && (
                <p role="status" className="px-2 py-3 text-row text-muted-foreground">
                  No match. Paste its link, or ask an agent to find it.
                </p>
              )}
            </div>
            <DialogFooter className="sm:justify-between">
              <Button variant="ghost" onClick={() => ask(text)}>
                Ask an agent
              </Button>
              <Button variant="outline" onClick={() => select(localSkill)}>
                <FolderIcon />
                Choose a folder
              </Button>
            </DialogFooter>
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle className="flex items-center gap-3">
                <ResourceIcon item={product} />
                {!added
                  ? 'Add ' + product.name
                  : pending
                    ? 'Setting up ' + product.name
                    : waiting.length
                      ? 'Sign in to ' + product.name
                      : product.name + ' is set up'}
              </DialogTitle>
              <DialogDescription>
                {!added
                  ? product.description
                  : waiting.length
                    ? 'Each harness keeps its own sign-in. You can also do this later.'
                    : 'New sessions can use it. Reload open sessions to use it there.'}
              </DialogDescription>
            </DialogHeader>
            {!added ? (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2 text-row">
                  <Publisher product={product} />
                  <span className="break-all text-muted-foreground">{product.source}</span>
                </div>
                <HarnessPicker product={product} chosen={chosen} choose={pick} />
                <div className="flex flex-wrap items-center justify-between gap-2 text-row">
                  <span>Use in</span>
                  <ScopeChoice project={project} choose={setProject} />
                </div>
                {chosen.includes('claude') &&
                  !chosen.includes('opencode') &&
                  product.routes.claude === 'Skill files' && (
                    <p className="text-row text-muted-foreground">
                      OpenCode also reads Claude Code Skills. A rule will keep this one off there.
                    </p>
                  )}
                {!product.verified && (
                  <p className="text-row text-status-warning-text">
                    Only add this if you trust {product.publisher}. Extensions can run code or read your files.
                  </p>
                )}
                <WrittenPlaces product={product} chosen={chosen} project={project} label="What will change" />
                <DialogFooter>
                  <Button variant="outline" onClick={() => (start ? close() : choose(undefined))}>
                    {start ? 'Cancel' : 'Back'}
                  </Button>
                  <Button
                    disabled={!chosen.length}
                    onClick={() => {
                      state.add(product, chosen, project)
                      record(product)
                      finish(true)
                    }}
                  >
                    {chosen.length === 1
                      ? 'Add to ' + profileName(chosen[0]!)
                      : chosen.length
                        ? 'Add to ' + chosen.length + ' harnesses'
                        : 'Add'}
                  </Button>
                </DialogFooter>
              </>
            ) : (
              <>
                <div className="text-row" aria-live="polite">
                  {profiles
                    .filter((p) => install?.access[p.mark] && install.access[p.mark] !== 'off')
                    .map((p) => (
                      <div key={p.mark} className="flex min-h-11 items-center gap-3 border-b last:border-b-0">
                        <ProviderMark provider={p} iconClassName="size-4" />
                        <span aria-hidden="true" className="mr-auto">
                          {p.name}
                        </span>
                        <HarnessStatus
                          mark={p.mark}
                          name={product.name}
                          status={install!.access[p.mark]!}
                          signIn={() => state.signIn(product, p.mark)}
                          retry={() => state.start(product, [p.mark])}
                        />
                      </div>
                    ))}
                </div>
                {install && marks.some((mark) => install.access[mark] === 'failed') && (
                  <p className="text-row text-muted-foreground">
                    {list(marks.filter((mark) => install.access[mark] === 'failed').map(profileName))} kept its previous
                    settings. The other harnesses are not affected.
                  </p>
                )}
                <DialogFooter>
                  <Button variant="outline" onClick={() => open(product)}>
                    View details
                  </Button>
                  <Button onClick={close}>Done</Button>
                </DialogFooter>
              </>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
