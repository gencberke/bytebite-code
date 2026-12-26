import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronRightMdIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import type { AccessDemo } from './extension-access-demo'
import { CollectionArtwork, ResourceIcon } from './extension-artwork'
import { InstalledList, LibraryFilters, kinds, type ExtensionRow, type LibraryFilter } from './extension-library'
import { collections, directory, folders, profiles, type Collection, type ExtensionSample } from './extension-samples'

type CatalogProps = {
  items: ExtensionSample[]
  query: string
  kind: string
  clear: () => void
  open: (item: ExtensionSample) => void
}
function matches(item: ExtensionSample, query: string, kind: string) {
  return (
    (!kind || kind === item.kind) &&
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
  const candidates = collection?.items ?? directory.flatMap((group) => group.items)
  const groups = kinds
    .map((type) => ({
      title: type + 's',
      items: candidates.filter((item) => item.kind === type && !items.includes(item) && matches(item, query, kind))
    }))
    .filter((g) => g.items.length)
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
      {collection && (
        <div className="space-y-1">
          <h2 className="text-title">{collection.name}</h2>
          <p className="text-muted-foreground">{collection.description}</p>
        </div>
      )}
      {groups.map((group) => (
        <section key={group.title} className="space-y-3">
          <h2 className="font-medium text-reading">{group.title}</h2>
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

const projectOptions = folders.map((name) => ({ name, id: name }))
const harnessOptions = profiles.map((provider) => ({ name: provider.name, id: provider.mark, provider }))

export function Installed({
  items,
  open,
  access,
  updated,
  review,
  filter,
  change
}: Pick<CatalogProps, 'items' | 'open'> & {
  access: AccessDemo
  updated: Set<string>
  review: (item: ExtensionSample) => void
  filter: LibraryFilter
  change: (next: LibraryFilter) => void
}) {
  const { project, harness, query, kind } = filter
  const rows: ExtensionRow[] = []
  for (const item of items) {
    if (!matches(item, query, kind) || (item.projectOnly && project && project !== 'ledger-api')) continue
    const supported = profiles.filter((p) => (!harness || p.mark === harness) && item.defaults[p.mark])
    if (!supported.length) continue
    const active = supported
      .map((profile) => ({
        profile,
        projects: (item.projectOnly ? ['ledger-api'] : project ? [project] : folders).filter(
          (folder) => access.read({ item, profile }, folder).enabled
        )
      }))
      .filter((p) => p.projects.length)
    const profile = supported[0]!
    const target = { item, profile }
    const { enabled, pendingReload } = access.read(target, project)
    const other = access.otherCopy(target, project)
    const single = !!harness && !!project
    const bundled =
      query.trim() && item.bundled?.find((child) => child.toLowerCase().includes(query.trim().toLowerCase()))
    const hasUpdate =
      item.update &&
      (!harness || item.update.profile === harness) &&
      (item.name !== 'PostgreSQL' || !project || project === 'ledger-api')
    const choose = () => {
      access.choose(project)
      access.chooseProfile(profile)
    }
    rows.push({
      ...item,
      id: item.name,
      description: bundled ? 'Includes ' + bundled : item.description,
      providers: active.map((p) => p.profile),
      summary: active.length
        ? 'Enabled in\n' + active.map((p) => p.profile.name + ' · ' + p.projects.join(', ')).join('\n')
        : 'Off for this selection',
      open: () => {
        if (single) choose()
        open(item)
      },
      review: hasUpdate && !updated.has(item.name) ? () => review(item) : undefined,
      hint: single
        ? [!enabled && other, (pendingReload || (hasUpdate && updated.has(item.name))) && 'Reload needed']
            .filter(Boolean)
            .join(' · ')
        : undefined,
      access: single
        ? {
            label: [item.name, profile.name, project].join(' · '),
            enabled,
            change: (on) => {
              choose()
              access.setChange({ ...target, next: on ? 'On' : 'Off' })
            }
          }
        : undefined
    })
  }
  return (
    <div className="space-y-4">
      <LibraryFilters value={filter} change={change} projects={projectOptions} harnesses={harnessOptions} />
      {access.notice && (
        <p role="status" className="text-row text-secondary-foreground">
          {access.notice}
        </p>
      )}
      {!rows.length && (
        <p role="status" className="py-16 text-center text-muted-foreground">
          No matching installed extensions
        </p>
      )}
      <InstalledList rows={rows} />
    </div>
  )
}
