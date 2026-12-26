// GEN-386. Browsing shows only installable samples. Management has one explicit target.
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronDownMdIcon, ChevronRightMdIcon, PlusIcon, UpgradeIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Switch } from '@/components/ui/switch'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { cn } from '@/lib/class-names'
import { ProfileChoice, ProjectChoice, type AccessDemo } from './extension-access-demo'
import { CollectionArtwork, ResourceIcon } from './extension-artwork'
import { collections, directory, types, type Collection, type ExtensionSample } from './extension-samples'

export function KindChoice({ kind, setKind }: { kind: string; setKind: (kind: string) => void }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button size="sm" variant="ghost" className="font-normal text-secondary-foreground">
          {kind || 'All types'}
          <ChevronDownMdIcon />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-40">
        <DropdownMenuRadioGroup value={kind} onValueChange={setKind}>
          <DropdownMenuRadioItem value="">All types</DropdownMenuRadioItem>
          {types.map((type) => (
            <DropdownMenuRadioItem value={type + 's'} key={type}>
              {type}s
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

type CatalogProps = {
  items: ExtensionSample[]
  query: string
  kind: string
  clear: () => void
  open: (item: ExtensionSample) => void
}
function matches(item: ExtensionSample, query: string, kind: string) {
  return (
    (!kind || kind === item.kind + 's') &&
    [item.name, item.source, item.kind, item.description, ...(item.bundled ?? [])]
      .join(' ')
      .toLowerCase()
      .includes(query.trim().toLowerCase())
  )
}
function Empty({ clear, installed }: { clear: () => void; installed: boolean }) {
  return (
    <div className="flex flex-col items-center gap-3 py-16">
      <p role="status" className="text-muted-foreground">
        {installed ? 'No matching installed extensions' : 'No matching extensions to install'}
      </p>
      <Button variant="outline" onClick={clear}>
        Clear filters
      </Button>
    </div>
  )
}

export function Discover({
  items,
  query,
  kind,
  clear,
  open,
  collection,
  selectCollection,
  install
}: CatalogProps & {
  collection?: Collection
  selectCollection: (collection: Collection) => void
  install: (item: ExtensionSample) => void
}) {
  const groups = (collection ? [{ title: collection.name, items: collection.items }] : directory)
    .map((group) => ({
      ...group,
      items: group.items.filter((item) => !items.includes(item) && matches(item, query, kind))
    }))
    .filter((group) => group.items.length)
  if (!groups.length) return <Empty clear={clear} installed={false} />
  return (
    <div className="flex flex-col gap-8">
      {!collection && !query && !kind && (
        <div className="grid gap-4 @3xl/panel:grid-cols-2">
          {collections.map((entry, i) => {
            const remaining = entry.items.filter((item) => !items.includes(item))
            return remaining.length ? (
              <RowButton
                key={entry.name}
                aria-label={'Browse ' + entry.name}
                onClick={() => selectCollection(entry)}
                className="surface-inset relative h-36 flex-col items-start justify-center gap-4 overflow-hidden px-6 @max-sm/panel:px-4"
              >
                <CollectionArtwork globe={i === 1} />
                <span className="relative flex gap-1.5">
                  {remaining.slice(0, 3).map((item) => (
                    <ResourceIcon key={item.name} item={item} size="tiny" />
                  ))}
                </span>
                <span className="relative flex flex-col gap-1">
                  <span className="flex items-center gap-1 text-reading font-medium">
                    {entry.name}
                    <ChevronRightMdIcon className="size-4" />
                  </span>
                  <span className="text-xs text-muted-foreground">
                    {remaining.length} {remaining.length === 1 ? 'extension' : 'extensions'}
                  </span>
                </span>
              </RowButton>
            ) : null
          })}
        </div>
      )}
      {groups.map((group) => (
        <section key={group.title} className="space-y-3">
          <h2 className="font-medium text-reading">{group.title}</h2>
          {collection && <p className="text-muted-foreground">{collection.description}</p>}
          <div className="grid gap-x-12 gap-y-1 @2xl/panel:grid-cols-2">
            {group.items.map((item) => (
              <div
                key={item.name}
                className="group -mx-2 flex min-w-0 items-center gap-1 rounded-lg px-2 hover:bg-accent focus-within:bg-accent"
              >
                <RowButton variant="quiet" onClick={() => open(item)} className="min-h-16 flex-1 gap-3 py-2">
                  <ResourceIcon item={item} />
                  <span className="flex min-w-0 flex-col gap-0.5">
                    <span className="flex min-w-0 items-center gap-2">
                      <span className="truncate font-medium">{item.name}</span>
                      <span className="shrink-0 text-xs text-muted-foreground">
                        {item.kind === 'MCP server' ? 'MCP' : item.kind}
                      </span>
                    </span>
                    <span className="truncate text-row text-muted-foreground">{item.description}</span>
                  </span>
                </RowButton>
                <IconButton
                  size="md"
                  label={'Install ' + item.name}
                  onClick={() => install(item)}
                  className="text-muted-foreground group-hover:text-foreground"
                >
                  <PlusIcon />
                </IconButton>
              </div>
            ))}
          </div>
        </section>
      ))}
    </div>
  )
}

export function Installed({
  items,
  query,
  kind,
  clear,
  open,
  access,
  updated,
  review
}: CatalogProps & { access: AccessDemo; updated: Set<string>; review: (item: ExtensionSample) => void }) {
  const { profile, project, global } = access
  const visible = items.filter((item) => matches(item, query, kind))
  return (
    <div className="space-y-4">
      <div className="sticky top-0 z-10 flex flex-wrap items-center justify-between gap-3 bg-panel py-1">
        <h2 className="font-medium text-reading">{global ? 'Profile defaults' : 'Project access'}</h2>
        <div className="flex flex-wrap items-center gap-2">
          <ProjectChoice project={project} onChoose={access.choose} />
          <ProfileChoice profile={profile} choose={access.chooseProfile} />
        </div>
      </div>
      {access.notice && (
        <p role="status" className="text-row text-secondary-foreground">
          {access.notice}
        </p>
      )}
      {!visible.length && <Empty clear={clear} installed />}
      <div>
        {visible.map((item) => {
          const target = { item, profile }
          const { enabled, base, rule, pendingReload } = access.read(target)
          const other = access.otherCopy(target)
          const bundled =
            query.trim() && item.bundled?.find((child) => child.toLowerCase().includes(query.toLowerCase()))
          const hasUpdate = item.update?.profile === profile.mark && !updated.has(item.name)
          const updatedHere = item.update && updated.has(item.name) && item.update.profile === profile.mark
          const hint = !base
            ? 'Unavailable for ' + profile.name
            : pendingReload || updatedHere
              ? (!enabled && other ? other + ' · ' : '') + 'Reload needed'
              : !enabled && other
                ? other
                : rule === 'Default'
                  ? 'Inherited'
                  : ''
          return (
            <div key={item.name} className="flex items-center gap-3 border-b last:border-b-0 @max-md/panel:gap-1">
              <RowButton
                variant="quiet"
                className="-ml-2 min-h-19 flex-1 gap-3 px-2 py-3 hover:bg-accent"
                onClick={() => open(item)}
              >
                <ResourceIcon item={item} />
                <span className="flex min-w-0 flex-col gap-1">
                  <span className="flex min-w-0 flex-wrap items-center gap-2">
                    <span className="truncate font-medium">{item.name}</span>
                    <span className="text-xs text-muted-foreground">{item.kind}</span>
                  </span>
                  <span className="truncate text-row text-muted-foreground">
                    {bundled ? 'Includes ' + bundled : item.description}
                  </span>
                  {hint && <span className="text-xs text-muted-foreground @lg/panel:hidden">{hint}</span>}
                </span>
              </RowButton>
              {hasUpdate && (
                <IconButton
                  label={'Review update for ' + item.name}
                  onClick={() => review(item)}
                  className="text-status-warning-text"
                >
                  <UpgradeIcon />
                </IconButton>
              )}
              <span
                className={cn(
                  'hidden text-xs text-muted-foreground @lg/panel:inline',
                  pendingReload && 'text-status-warning-text'
                )}
              >
                {hint}
              </span>
              {base ? (
                <Switch
                  checked={enabled}
                  aria-label={[item.name, profile.name, project, rule].join(' · ')}
                  onCheckedChange={(on) => access.setChange({ ...target, next: on ? 'On' : 'Off' })}
                />
              ) : null}
              <IconButton label={'Configure ' + item.name} onClick={() => open(item)} className="text-muted-foreground">
                <ChevronRightMdIcon />
              </IconButton>
            </div>
          )
        })}
      </div>
    </div>
  )
}
