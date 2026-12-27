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
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { PlusIcon } from '@/components/ui/icons'
import { Switch } from '@/components/ui/switch'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import { ResourceIcon } from './extension-artwork'
import { folders, profiles, type Profile } from './extension-samples'
import { HarnessStatus, Publisher, WrittenPlaces } from './shared-harnesses'
import type { SharedInstalls } from './shared-install-state'
import { list, marks, profileName, type Install, type Product, type ProposedChange } from './shared-samples'

export function SharedProductDetail({
  product,
  install,
  state,
  ask,
  removed
}: {
  product: Product
  install: Install
  state: SharedInstalls
  ask: (request: string, change: ProposedChange['kind']) => void
  removed: () => void
}) {
  const [removing, remove] = useState(false)
  const on = marks.filter((mark) => install.access[mark] && install.access[mark] !== 'off')
  const failed = on.some((mark) => install.access[mark] === 'failed')
  const except = (project: string, next?: Profile[]) =>
    state.edit(product.id, (current) => {
      const exceptions = { ...current.exceptions }
      if (next) exceptions[project] = next
      else delete exceptions[project]
      return { ...current, exceptions }
    })
  const others = folders.filter((name) => !install.exceptions[name])
  return (
    <div className="space-y-8">
      <header className="flex flex-wrap items-center gap-4">
        <ResourceIcon item={product} size="large" />
        <div className="min-w-0 flex-1 basis-60 space-y-1">
          <h1 className="text-title">{product.name}</h1>
          <p>{product.description}</p>
          <Publisher product={product} />
        </div>
        <Button variant="outline" size="sm" onClick={() => remove(true)}>
          Remove…
        </Button>
      </header>
      {install.addedBy && (
        <p className="text-muted-foreground">
          Added by {install.addedBy.agent} in “{install.addedBy.session}”
        </p>
      )}
      <section className="space-y-2">
        <h2 className="text-reading font-medium">Harnesses</h2>
        <p className="text-muted-foreground">
          {install.project
            ? 'Only in ' + install.project + '.'
            : 'Used in all projects, unless a project differs below.'}
        </p>
        <div>
          {profiles.map((profile) => {
            const { mark, name } = profile
            const status = install.access[mark] ?? 'off'
            const route = product.routes[mark]
            return (
              <div key={mark} className="flex min-h-14 flex-wrap items-center gap-3 border-b py-2 last:border-b-0">
                <ProviderMark provider={profile} iconClassName="size-5" />
                <span className="mr-auto flex flex-col">
                  <span aria-hidden="true">{name}</span>
                  <span className="text-xs text-muted-foreground">{route ?? 'Not available'}</span>
                </span>
                {status !== 'off' && (
                  <HarnessStatus
                    mark={mark}
                    name={product.name}
                    status={status}
                    signIn={() => state.signIn(product, mark)}
                    retry={() => state.start(product, [mark])}
                  />
                )}
                <Switch
                  checked={status !== 'off'}
                  disabled={!route}
                  aria-label={'Use ' + product.name + ' in ' + name}
                  onCheckedChange={(value) => (value ? state.start(product, [mark]) : state.turnOff(product, mark))}
                />
              </div>
            )
          })}
        </div>
        <Button
          variant="ghost"
          size="sm"
          className="-ml-3"
          onClick={() =>
            failed
              ? ask('Find out why ' + product.name + ' could not be set up and suggest a fix.', 'retry')
              : ask('Change how ' + product.name + ' is set up: ', 'project')
          }
        >
          {failed ? 'Ask an agent to look into it' : 'Ask an agent to change this'}
        </Button>
      </section>
      {!install.project && (
        <section className="space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-reading font-medium">Project differences</h2>
            {others.length > 0 && (
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="ghost" size="sm">
                    <PlusIcon />
                    Add project
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {others.map((name) => (
                    <DropdownMenuItem key={name} onSelect={() => except(name, on)}>
                      {name}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            )}
          </div>
          {!Object.keys(install.exceptions).length && (
            <p className="text-muted-foreground">Every project uses the harnesses above.</p>
          )}
          {Object.entries(install.exceptions).map(([project, enabled]) => (
            <div key={project} className="flex min-h-14 flex-wrap items-center gap-3 border-b last:border-b-0">
              <span className="mr-auto flex flex-col">
                <span>{project}</span>
                <span className="text-xs text-muted-foreground">
                  {enabled.length ? 'On in ' + list(enabled.map(profileName)) : 'Off in this project'}
                </span>
              </span>
              <span role="group" aria-label={'Harnesses in ' + project} className="flex gap-1">
                {profiles.map((profile) => {
                  const active = enabled.includes(profile.mark)
                  return (
                    <Tooltip key={profile.mark}>
                      <TooltipTrigger asChild>
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          aria-label={profile.name}
                          aria-pressed={active}
                          disabled={!product.routes[profile.mark]}
                          onClick={() =>
                            except(
                              project,
                              active ? enabled.filter((mark) => mark !== profile.mark) : [...enabled, profile.mark]
                            )
                          }
                        >
                          <ProviderMark
                            provider={profile}
                            iconClassName="size-4"
                            className={cn(!active && 'opacity-50')}
                          />
                        </Button>
                      </TooltipTrigger>
                      <TooltipContent>{profile.name + (active ? ' · On' : ' · Off')}</TooltipContent>
                    </Tooltip>
                  )
                })}
              </span>
              <Button variant="ghost" size="sm" className="text-muted-foreground" onClick={() => except(project)}>
                Reset
              </Button>
            </div>
          ))}
        </section>
      )}
      {product.kind === 'Skill' && (
        <section className="flex items-center justify-between gap-4">
          <div className="space-y-1">
            <h2 className="text-reading font-medium">Let agents choose this Skill</h2>
            <p className="text-muted-foreground">When off, it runs only if you pick it with /.</p>
          </div>
          <Switch
            aria-label="Let agents choose this Skill"
            checked={install.automatic}
            onCheckedChange={(automatic) => state.edit(product.id, (current) => ({ ...current, automatic }))}
          />
        </section>
      )}
      <WrittenPlaces product={product} chosen={on} project={install.project} label="Files and sources" />
      {removing && (
        <Dialog open onOpenChange={remove}>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>Remove {product.name}?</DialogTitle>
              <DialogDescription>
                Removes it from every harness and project. Open sessions may keep it until they reload.
                {product.signIn && ' Your ' + product.name + ' account is not affected.'}
              </DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <Button variant="outline" onClick={() => remove(false)}>
                Cancel
              </Button>
              <Button
                variant="destructive"
                onClick={() => {
                  removed()
                  state.remove(product)
                }}
              >
                Remove
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  )
}
