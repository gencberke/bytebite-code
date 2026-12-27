import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { CheckLgIcon, ChevronRightMdIcon, FolderIcon, FoldersIcon, ShieldCheckIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { RowButton } from '@/components/ui/row-button'
import { SelectButton } from '@/components/ui/select-button'
import { cn } from '@/lib/class-names'
import { folders, profiles, type Profile } from './extension-samples'
import { destination, profileName, type Product, type Status } from './shared-samples'

export function Publisher({ product }: { product: Product }) {
  return (
    <span className="inline-flex min-w-0 items-center gap-1 text-muted-foreground">
      {product.verified && <ShieldCheckIcon className="size-3.5 shrink-0" />}
      <span className="truncate">
        {product.verified ? 'Verified · ' + product.publisher : product.publisher + ' · Not verified'}
      </span>
    </span>
  )
}

export function HarnessStatus({
  mark,
  name,
  status,
  signIn,
  retry
}: {
  mark: Profile
  name: string
  status: Status
  signIn: () => void
  retry: () => void
}) {
  if (status === 'off') return <span className="text-muted-foreground">Off</span>
  if (status === 'adding' || status === 'waiting')
    return (
      <span className="inline-flex items-center gap-1.5 text-muted-foreground">
        <PendingIcon className="size-3.5" />
        {status === 'adding' ? 'Adding…' : 'Finish in your browser'}
      </span>
    )
  if (status === 'signIn')
    return mark === 'antigravity' ? (
      <span className="text-status-warning-text">Sign in from Antigravity</span>
    ) : (
      <Button
        size="sm"
        variant="outline"
        aria-label={'Sign in to ' + name + ' for ' + profileName(mark)}
        onClick={signIn}
      >
        Sign in
      </Button>
    )
  if (status === 'failed')
    return (
      <span className="inline-flex items-center gap-2 text-destructive">
        Could not save
        <Button
          size="sm"
          variant="outline"
          className="text-foreground"
          aria-label={'Try ' + name + ' again for ' + profileName(mark)}
          onClick={retry}
        >
          Try again
        </Button>
      </span>
    )
  return (
    <span className="inline-flex items-center gap-1.5 text-muted-foreground">
      <CheckLgIcon className="size-3.5" />
      Ready
    </span>
  )
}

export function HarnessPicker({
  product,
  chosen,
  choose
}: {
  product: Product
  chosen: Profile[]
  choose: (marks: Profile[]) => void
}) {
  return (
    <div role="group" aria-label="Harnesses" className="text-row">
      {profiles.map((profile) => {
        const route = product.routes[profile.mark]
        const on = chosen.includes(profile.mark)
        return (
          <label key={profile.mark} className="flex min-h-10 items-center gap-3 border-b last:border-b-0">
            <Checkbox
              checked={on}
              disabled={!route}
              aria-label={profile.name}
              onCheckedChange={() =>
                choose(on ? chosen.filter((mark) => mark !== profile.mark) : [...chosen, profile.mark])
              }
            />
            <ProviderMark provider={profile} iconClassName="size-4" />
            <span aria-hidden="true">{profile.name}</span>
            <span className="ml-auto text-muted-foreground">{route ?? 'Not available'}</span>
          </label>
        )
      })}
    </div>
  )
}

export function ScopeChoice({ project, choose }: { project: string; choose: (project: string) => void }) {
  const Icon = project ? FolderIcon : FoldersIcon
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <SelectButton aria-label={'Use in: ' + (project || 'All projects')}>
          <span className="flex items-center gap-2">
            <Icon className="size-4 text-muted-foreground" />
            {project || 'All projects'}
          </span>
        </SelectButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="min-w-48">
        <DropdownMenuRadioGroup value={project} onValueChange={choose}>
          <DropdownMenuRadioItem value="">All projects</DropdownMenuRadioItem>
          {folders.map((name) => (
            <DropdownMenuRadioItem key={name} value={name}>
              {name}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** The exact places a change writes to, out of the way until someone wants them. */
export function WrittenPlaces({
  product,
  chosen,
  project,
  label
}: {
  product: Product
  chosen: Profile[]
  project?: string
  label: string
}) {
  const [open, show] = useState(false)
  return (
    <div className="text-row">
      <RowButton
        variant="quiet"
        aria-expanded={open}
        className="min-h-control-sm w-auto text-muted-foreground hover:text-foreground"
        onClick={() => show(!open)}
      >
        <ChevronRightMdIcon
          className={cn('size-3.5 transition-transform motion-reduce:transition-none', open && 'rotate-90')}
        />
        {label}
      </RowButton>
      {open && (
        <dl className="surface-inset mt-2 space-y-2 p-3">
          {Object.values(product.routes).includes('Skill files') && (
            <div className="flex flex-wrap justify-between gap-x-4">
              <dt>Library copy</dt>
              <dd className="font-mono break-all text-muted-foreground">~/.bytebite-code/skills/{product.id}</dd>
            </div>
          )}
          {profiles
            .filter((p) => chosen.includes(p.mark))
            .map((p) => (
              <div key={p.mark} className="flex flex-wrap justify-between gap-x-4">
                <dt>{p.name}</dt>
                <dd
                  className={cn('break-all text-muted-foreground', product.routes[p.mark] !== 'Plugin' && 'font-mono')}
                >
                  {destination(product, p.mark, project)}
                </dd>
              </div>
            ))}
        </dl>
      )}
    </div>
  )
}
