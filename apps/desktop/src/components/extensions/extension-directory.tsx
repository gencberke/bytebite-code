import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronRightMdIcon, PlusIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { CollectionArtwork, ResourceIcon } from './extension-artwork'
import { kinds, type ExtensionIdentity } from './extension-library'
type Listing = ExtensionIdentity & { description: string; source: string; bundled?: string[] }
export type Collection<T> = { name: string; description: string; items: T[] }

type CatalogProps<T> = {
  items: T[]
  query: string
  kind: string
  clear: () => void
  open: (item: T) => void
}
export function matches(item: Listing, query: string, kind: string) {
  return (
    (!kind || kind === item.kind) &&
    [item.name, item.source, item.kind, item.description, ...(item.bundled ?? [])]
      .join(' ')
      .toLowerCase()
      .includes(query.trim().toLowerCase())
  )
}
function Empty({ clear }: { clear: () => void }) {
  return (
    <div className="flex flex-col items-center gap-3 py-16">
      <p role="status" className="text-muted-foreground">
        No matching extensions to install
      </p>
      <Button variant="outline" onClick={clear}>
        Clear filters
      </Button>
    </div>
  )
}

export function Directory<T extends Listing>({
  collections,
  offerings,
  items,
  query,
  kind,
  clear,
  open,
  collection,
  selectCollection,
  install
}: CatalogProps<T> & {
  collections: Collection<T>[]
  offerings: T[]
  collection?: Collection<T>
  selectCollection: (collection: Collection<T>) => void
  install: (item: T) => void
}) {
  const candidates = collection?.items ?? offerings
  const groups = kinds
    .map((type) => ({
      title: type + 's',
      items: candidates.filter((item) => item.kind === type && !items.includes(item) && matches(item, query, kind))
    }))
    .filter((g) => g.items.length)
  if (!groups.length) return <Empty clear={clear} />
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
